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
use q3core::region::{bytes_of, from_bytes};
use q3shared::error::ComResult;
use q3shared::global::Global;

use q3shared::c;
use q3shared::modules::GameExports;
use q3shared::q_math::{vec3_origin, AngleVectors, MatrixMultiply, PerpendicularVector};
use q3shared::q_shared::Q_strncpyz;
use q3shared::{c_ftoi, FloatAsInt};
use qcommon::cm::load::{CM_EntityString, CM_InlineModel, CM_LeafArea, CM_LeafCluster, CM_ModelBounds};
use qcommon::cm::test::{CM_AdjustAreaPortalState, CM_AreasConnected, CM_ClusterPVS, CM_PointLeafnum};
use qcommon::cm::trace::CM_TransformedBoxTrace;
use qcommon::cmd::{Cbuf_ExecuteText, Cmd_Argc, Cmd_ArgvBuffer};
use qcommon::common::{Com_Milliseconds, Com_RealTime};
use qcommon::cvar::{
    Cvar_Get, Cvar_InfoString, Cvar_Register, Cvar_Set, Cvar_Update, Cvar_VariableIntegerValue,
    Cvar_VariableStringBuffer, Cvar_VariableValue,
};
use qcommon::files::{FS_FCloseFile, FS_FOpenFileByMode, FS_GetFileList, FS_Read, FS_Seek, FS_Write};
use qcommon::host::ModuleImports;
use qcommon::vm::{
    current_vm, game_exports, vm_call, vm_call_native, vm_create, vm_free, vm_get, vm_restart, SyscallArgs, Vm,
    VmHandle,
};
use q3zero::Words;

use crate::engine::{Sys_Milliseconds, Sys_SnapVector};
use crate::game_imports::GAME_IMPORTS;
use crate::state::{enter, park, GameMem, ServerState, SvState};
use crate::sv_bot::{
    BotImport_DebugPolygonCreate, BotImport_DebugPolygonDelete, SV_BotAllocateClient, SV_BotFreeClient,
    SV_BotGetConsoleMessage, SV_BotGetSnapshotEntity, SV_BotLibSetup, SV_BotLibShutdown, BOT,
};
use crate::sv_client::{SV_ClientThink, SV_DropClient};
use crate::sv_init::{SV_GetConfigstring, SV_GetUserinfo, SV_SetConfigstring, SV_SetUserinfo};
use crate::sv_main::sv_maxclients;
use crate::sv_world::{
    SV_AreaEntities, SV_ClipHandleForEntity, SV_LinkEntity, SV_PointContents, SV_Trace, SV_UnlinkEntity,
};
use q3botlib::be_interface::BotLib;
use q3types::*;

/// The botlib (sv_bot.c's `botlib_export`), from SV_BotInitBotLib on.
pub static BOTLIB: Global<Option<&'static dyn BotLib>> = Global::new(None);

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
        SV_SendServerCommand!(&mut *sv, None, c"%s", text.as_ptr())?;
    } else {
        if clientNum < 0 || clientNum >= sv_maxclients.get().integer() {
            return Ok(());
        }
        SV_SendServerCommand!(&mut *sv, Some(clientNum as usize), c"%s", text.as_ptr())?;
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
        return com_err!(ERR_DROP as c_int, c!("SV_SetBrushModel: %s isn't a brush model"), name.as_ptr());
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

/// VMF: a float passed in the low 32 bits of the argument.
#[inline]
fn vmf(x: isize) -> f32 {
    f32::from_bits(x as c_int as u32)
}

/// A plain struct of the module interface, viewed as its words, so a
/// bytecode module's copy of it (little-endian bytes in the VM's memory) is
/// read and written without a pointer. Every type listed has only 4-byte
/// integers and floats and arrays of bytes, which `words!` checks the size
/// and alignment of.
#[repr(transparent)]
#[derive(Clone, Copy)]
struct W<T>(T);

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

q3zero::words!(
    W<vmCvar_t>,
    W<trace_t>,
    W<usercmd_t>,
    W<qtime_t>,
    W<pc_token_t>,
    W<bot_input_t>,
    W<bot_entitystate_t>,
    W<aas_entityinfo_t>,
    W<aas_areainfo_t>,
    W<aas_altroutegoal_t>,
    W<aas_predictroute_t>,
    W<aas_clientmove_t>,
    W<bot_match_t>,
    W<bot_goal_t>,
    W<bot_initmove_t>,
    W<bot_moveresult_t>,
    W<weaponinfo_t>,
    W<ConsoleHead>,
);

/// `n` structs at argument `i` (bounds-checked: past the end of the data
/// segment is ERR_DROP)
fn rds<T: Default + Copy>(vm: &Vm, args: &SyscallArgs, i: usize, n: usize) -> ComResult<Vec<T>>
where
    W<T>: Words,
{
    let b = vm.arg_read(args, i, n.saturating_mul(size_of::<T>()))?;
    let mut v = Vec::with_capacity(n);
    for rec in b.chunks_exact(size_of::<T>()) {
        let mut w = W(T::default());
        for (d, c) in w.words_mut().iter_mut().zip(rec.chunks_exact(4)) {
            *d = i32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        }
        v.push(w.0);
    }
    Ok(v)
}

/// The struct at argument `i`
fn rd<T: Default + Copy>(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<T>
where
    W<T>: Words,
{
    Ok(rds::<T>(vm, args, i, 1)?.pop().unwrap_or_default())
}

/// The struct at argument `i`, None if it is NULL
fn rd_opt<T: Default + Copy>(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<Option<T>>
where
    W<T>: Words,
{
    if vm.arg_is_null(args, i) {
        return Ok(None);
    }
    rd(vm, args, i).map(Some)
}

/// Writes the structs at argument `i`
fn wrs<T: Copy>(vm: &Vm, args: &SyscallArgs, i: usize, v: &[T]) -> ComResult<()>
where
    W<T>: Words,
{
    let mut b = Vec::with_capacity(v.len() * size_of::<T>());
    for t in v {
        b.extend(W(*t).words().iter().flat_map(|w| w.to_le_bytes()));
    }
    vm.arg_write(args, i, &b)
}

/// Writes the struct at argument `i`
fn wr<T: Copy>(vm: &Vm, args: &SyscallArgs, i: usize, v: &T) -> ComResult<()>
where
    W<T>: Words,
{
    wrs(vm, args, i, std::slice::from_ref(v))
}

/// The struct at argument `i`, as `f` changes it (what `f` leaves alone
/// stays as it was in the module's memory)
fn io<T: Default + Copy, R>(vm: &Vm, args: &SyscallArgs, i: usize, f: impl FnOnce(&mut T) -> R) -> ComResult<R>
where
    W<T>: Words,
{
    let mut t = rd::<T>(vm, args, i)?;
    let r = f(&mut t);
    wr(vm, args, i, &t)?;
    Ok(r)
}

/// The vector at argument `i`
fn rd3(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<vec3_t> {
    let f = vm.arg_floats(args, i, 3)?;
    Ok([f[0], f[1], f[2]])
}

/// A vector that may be NULL
fn rd3_opt(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<Option<vec3_t>> {
    if vm.arg_is_null(args, i) {
        return Ok(None);
    }
    rd3(vm, args, i).map(Some)
}

fn wr3(vm: &Vm, args: &SyscallArgs, i: usize, v: &vec3_t) -> ComResult<()> {
    vm.arg_write_floats(args, i, v)
}

/// The vector at argument `i`, as `f` changes it
fn io3<R>(vm: &Vm, args: &SyscallArgs, i: usize, f: impl FnOnce(&mut vec3_t) -> R) -> ComResult<R> {
    let mut v = rd3(vm, args, i)?;
    let r = f(&mut v);
    wr3(vm, args, i, &v)?;
    Ok(r)
}

/// The int at argument `i`, as `f` changes it
fn io_int<R>(vm: &Vm, args: &SyscallArgs, i: usize, f: impl FnOnce(&mut c_int) -> R) -> ComResult<R> {
    let mut v = vm.arg_ints(args, i, 1)?[0];
    let r = f(&mut v);
    vm.arg_write_ints(args, i, &[v])?;
    Ok(r)
}

/// The float at argument `i`, as `f` changes it
fn io_f32<R>(vm: &Vm, args: &SyscallArgs, i: usize, f: impl FnOnce(&mut f32) -> R) -> ComResult<R> {
    let mut v = vm.arg_floats(args, i, 1)?[0];
    let r = f(&mut v);
    vm.arg_write_floats(args, i, &[v])?;
    Ok(r)
}

/// `n` bytes at argument `i` as a `c_char` buffer the engine fills: read,
/// handed to `f`, written back (what `f` leaves alone stays as it was)
fn char_io<R>(
    vm: &Vm,
    args: &SyscallArgs,
    i: usize,
    n: usize,
    f: impl FnOnce(&mut [c_char]) -> R,
) -> ComResult<R> {
    let mut buf: Vec<c_char> = vm.arg_read(args, i, n)?.iter().map(|&b| b as c_char).collect();
    let r = f(&mut buf);
    let out: Vec<u8> = buf.iter().map(|&c| c as u8).collect();
    vm.arg_write(args, i, &out)?;
    Ok(r)
}

/// [`char_io`] of an output buffer whose element count is argument `k`, cut
/// to what fits
fn counted_io<R>(
    vm: &Vm,
    args: &SyscallArgs,
    i: usize,
    k: usize,
    f: impl FnOnce(&mut [c_char]) -> R,
) -> ComResult<R> {
    let n = vm.arg_count(args, i, args[k] as c_int, 1).max(0) as usize;
    char_io(vm, args, i, n, f)
}

/// ERR_DROP unless `n` bytes lie inside the module's memory at argument `i`
fn check_block(vm: &Vm, args: &SyscallArgs, i: usize, n: usize) -> ComResult<()> {
    if n != 0 && vm.arg_room(args, i).is_none_or(|r| n > r) {
        vm.arg_read(args, i, n)?;
    }
    Ok(())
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

/// BotReplaceSynonyms lengthens the string in place, up to MAX_MESSAGE_SIZE
/// bytes with its terminator. The botlib works in a buffer of that size
/// (more if the string is longer), and what fits before the end of a
/// bytecode module's segment is copied back, cut and terminated at the end.
fn replace_synonyms(vm: &Vm, args: &SyscallArgs) -> ComResult<()> {
    let s = vm.arg_string(args, 1, usize::MAX)?;
    let len = s.as_bytes_with_nul().len();
    let mut buf = vec![0 as c_char; len.max(MAX_MESSAGE_SIZE as usize)];
    for (d, &b) in buf.iter_mut().zip(s.as_bytes()) {
        *d = b as c_char;
    }
    botlib().BotReplaceSynonyms(&mut buf, args[2] as c_ulong);
    let mut n = buf.iter().position(|&c| c == 0).map_or(buf.len(), |n| n) + 1;
    if let Some(room) = vm.arg_room(args, 1) {
        n = n.min(room);
    }
    let mut out: Vec<u8> = buf[..n].iter().map(|&c| c as u8).collect();
    if let Some(last) = out.last_mut() {
        *last = 0;
    }
    vm.arg_write(args, 1, &out)
}

/// `n` integers at argument `i` the engine fills up to its count (argument
/// `k`, cut to what fits): read, changed by `f`, written back
fn int_list_io<R>(
    vm: &Vm,
    args: &SyscallArgs,
    i: usize,
    k: usize,
    f: impl FnOnce(&mut [c_int]) -> R,
) -> ComResult<R> {
    let n = vm.arg_count(args, i, args[k] as c_int, size_of::<c_int>()).max(0) as usize;
    let mut list = vm.arg_ints(args, i, n)?;
    let r = f(&mut list);
    vm.arg_write_ints(args, i, &list)?;
    Ok(r)
}

/// G_TRACE and G_TRACECAPSULE
fn trace_call(vm: &Vm, args: &SyscallArgs, capsule: c_int) -> ComResult<()> {
    let start = rd3(vm, args, 2)?;
    let mins = rd3_opt(vm, args, 3)?;
    let maxs = rd3_opt(vm, args, 4)?;
    let end = rd3(vm, args, 5)?;
    let results = {
        let sv = enter();
        SV_Trace(&sv, &start, mins.as_ref(), maxs.as_ref(), &end, args[6] as c_int, args[7] as c_int, capsule)?
    };
    wr(vm, args, 1, &results)
}

/// G_ENTITY_CONTACT and G_ENTITY_CONTACTCAPSULE
fn entity_contact_call(vm: &Vm, args: &SyscallArgs, capsule: c_int) -> ComResult<isize> {
    let mins = rd3(vm, args, 1)?;
    let maxs = rd3(vm, args, 2)?;
    let ent = rd_ent(vm, args, 3)?;
    Ok(SV_EntityContact(&mins, &maxs, &ent, capsule)? as isize)
}

/// The game's entity at argument `i` (a copy of its shared part)
fn rd_ent(vm: &Vm, args: &SyscallArgs, i: usize) -> ComResult<sharedEntity_t> {
    let b = vm.arg_read(args, i, size_of::<sharedEntity_t>())?;
    Ok(from_bytes::<sharedEntity_t>(&b).unwrap_or_default())
}

fn wr_ent(vm: &Vm, args: &SyscallArgs, i: usize, e: &sharedEntity_t) -> ComResult<()> {
    vm.arg_write(args, i, bytes_of(e))
}

/// G_LOCATE_GAME_DATA: the server reaches entities up to numGEntities, and
/// any number below MAX_GENTITIES the game names (a trace's pass entity, a
/// client's), and game clients up to sv_maxclients, each through the
/// module's struct size (the game's arrays are MAX_GENTITIES and
/// MAX_CLIENTS long)
fn locate_game_data(vm: &Vm, args: &SyscallArgs) -> ComResult<()> {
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
    Ok(())
}

/// The module is making a system call.
///
/// Pointer arguments are copied in and out of the module's data segment
/// (`rd`/`wr`/`io` for structs, `rd3`/`io3` for vectors, `counted_io` for a
/// (buffer, size) output cut to what fits): past the end of a bytecode
/// module's data segment these are ERR_DROP. The server's state is entered
/// only by the calls that use it, and never around the botlib's (its
/// imports enter it).
pub fn SV_GameSystemCalls(vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let a = |i: usize| args[i];
    let ai = |i: usize| args[i] as c_int;
    // a C string the engine reads (its NUL must come before the segment's
    // end); one that may be NULL
    let vms = |i: usize| vm.arg_string(args, i, usize::MAX);
    let vso = |i: usize| -> ComResult<Option<CString>> {
        if vm.arg_is_null(args, i) {
            Ok(None)
        } else {
            vms(i).map(Some)
        }
    };
    let v3 = |i: usize| rd3(vm, args, i);
    // the bot's inventory: ai_main.h's int inventory[MAX_ITEMS] (256)
    let inventory = |i: usize| vm.arg_ints(args, i, 256);
    let goal = |i: usize| rd::<bot_goal_t>(vm, args, i);
    // a length argument, as the bytes it covers (none if negative)
    let len = |k: usize| (args[k] as c_int).max(0) as usize;
    let vmf_ = |i: usize| vmf(args[i]);
    const VEC3: usize = size_of::<vec3_t>();
    const INT: usize = size_of::<c_int>();
    macro_rules! bl {
        ($f:ident $(, $a:expr)* $(,)?) => {
            botlib().$f($($a),*)
        };
    }

    // the C switches on the whole intptr_t: a number outside the enums'
    // 32-bit range matches no case
    let n = a(0);
    let callnum = if n as u32 as isize == n { n as u32 } else { u32::MAX };
    Ok(match callnum {
        G_PRINT => {
            let s = vms(1)?;
            com_printf!(c!("%s"), s.as_ptr());
            0
        }
        G_ERROR => {
            let s = vms(1)?;
            return com_err!(ERR_DROP as c_int, c!("%s"), s.as_ptr());
        }
        G_MILLISECONDS => Sys_Milliseconds() as isize,
        G_CVAR_REGISTER => {
            let (name, default) = (vms(2)?, vms(3)?);
            if vm.arg_is_null(args, 1) {
                Cvar_Register(None, &name, &default, ai(4))?;
            } else {
                io(vm, args, 1, |c: &mut vmCvar_t| Cvar_Register(Some(c), &name, &default, ai(4)))??;
            }
            0
        }
        G_CVAR_UPDATE => {
            io(vm, args, 1, |c: &mut vmCvar_t| Cvar_Update(c))??;
            0
        }
        G_CVAR_SET => {
            Cvar_Set(&vms(1)?, &vms(2)?)?;
            0
        }
        G_CVAR_VARIABLE_INTEGER_VALUE => Cvar_VariableIntegerValue(&vms(1)?) as isize,
        G_CVAR_VARIABLE_STRING_BUFFER => {
            let name = vms(1)?;
            counted_io(vm, args, 2, 3, |b| Cvar_VariableStringBuffer(&name, b))?;
            0
        }
        G_ARGC => Cmd_Argc() as isize,
        G_ARGV => {
            counted_io(vm, args, 2, 3, |b| Cmd_ArgvBuffer(ai(1), b))?;
            0
        }
        G_SEND_CONSOLE_COMMAND => {
            let (when, text) = (ai(1), vms(2)?);
            if when == EXEC_NOW as c_int {
                // the commands run the server's own handlers
                park(&mut enter(), || Cbuf_ExecuteText(when, &text))?;
            } else {
                Cbuf_ExecuteText(when, &text)?;
            }
            0
        }

        G_FS_FOPEN_FILE => {
            let path = vms(1)?;
            let null = vm.arg_is_null(args, 2);
            if !null {
                vm.arg_ints(args, 2, 1)?; // the handle's room, before the file is opened
            }
            let (r, h) = FS_FOpenFileByMode(&path, a(3) as fsMode_t)?;
            if null {
                // the module only wants the length: no handle is kept
                if h != 0 {
                    FS_FCloseFile(h)?;
                }
            } else {
                vm.arg_write_ints(args, 2, &[h])?;
            }
            r as isize
        }
        G_FS_READ => {
            let mut buf = vm.arg_read(args, 1, len(2))?;
            FS_Read(&mut buf, ai(3))?;
            vm.arg_write(args, 1, &buf)?;
            0
        }
        G_FS_WRITE => {
            let buf = vm.arg_read(args, 1, len(2))?;
            FS_Write(&buf, ai(3))?;
            0
        }
        G_FS_FCLOSE_FILE => {
            FS_FCloseFile(ai(1))?;
            0
        }
        G_FS_GETFILELIST => {
            let (path, ext) = (vms(1)?, vms(2)?);
            counted_io(vm, args, 3, 4, |b| FS_GetFileList(&path, &ext, b))?? as isize
        }
        G_FS_SEEK => FS_Seek(ai(1), a(2) as c_long, ai(3))? as isize,

        G_LOCATE_GAME_DATA => {
            locate_game_data(vm, args)?;
            0
        }
        G_DROP_CLIENT => {
            let reason = vms(2)?;
            SV_GameDropClient(&mut enter(), ai(1), &reason)?;
            0
        }
        G_SEND_SERVER_COMMAND => {
            let text = vms(2)?;
            SV_GameSendServerCommand(&mut enter(), ai(1), &text)?;
            0
        }
        G_LINKENTITY => {
            let mut ent = rd_ent(vm, args, 1)?;
            SV_LinkEntity(&mut enter(), &mut ent)?;
            wr_ent(vm, args, 1, &ent)?;
            0
        }
        G_UNLINKENTITY => {
            let mut ent = rd_ent(vm, args, 1)?;
            SV_UnlinkEntity(&mut enter(), &mut ent)?;
            wr_ent(vm, args, 1, &ent)?;
            0
        }
        G_ENTITIES_IN_BOX => {
            let (mins, maxs) = (v3(1)?, v3(2)?);
            int_list_io(vm, args, 3, 4, |list| SV_AreaEntities(&enter(), &mins, &maxs, list))? as isize
        }
        G_ENTITY_CONTACT => entity_contact_call(vm, args, /*int capsule*/ 0)?,
        G_ENTITY_CONTACTCAPSULE => entity_contact_call(vm, args, /*int capsule*/ 1)?,
        G_TRACE => {
            trace_call(vm, args, /*int capsule*/ 0)?;
            0
        }
        G_TRACECAPSULE => {
            trace_call(vm, args, /*int capsule*/ 1)?;
            0
        }
        G_POINT_CONTENTS => SV_PointContents(&enter(), &v3(1)?, ai(2))? as isize,
        G_SET_BRUSH_MODEL => {
            let mut ent = rd_ent(vm, args, 1)?;
            if vm.arg_is_null(args, 2) {
                return com_err!(ERR_DROP as c_int, c!("SV_SetBrushModel: NULL"));
            }
            let name = vms(2)?;
            SV_SetBrushModel(&mut enter(), &mut ent, &name)?;
            wr_ent(vm, args, 1, &ent)?;
            0
        }
        G_IN_PVS => SV_inPVS(&v3(1)?, &v3(2)?)? as isize,
        G_IN_PVS_IGNORE_PORTALS => SV_inPVSIgnorePortals(&v3(1)?, &v3(2)?)? as isize,

        G_SET_CONFIGSTRING => {
            let val = vso(2)?;
            SV_SetConfigstring(&mut enter(), ai(1), val.as_deref().unwrap_or_default())?;
            0
        }
        G_GET_CONFIGSTRING => {
            counted_io(vm, args, 2, 3, |b| SV_GetConfigstring(&enter(), ai(1), b))??;
            0
        }
        G_SET_USERINFO => {
            let val = vms(2)?;
            SV_SetUserinfo(&mut enter(), ai(1), &val)?;
            0
        }
        G_GET_USERINFO => {
            counted_io(vm, args, 2, 3, |b| SV_GetUserinfo(&enter(), ai(1), b))??;
            0
        }
        G_GET_SERVERINFO => {
            counted_io(vm, args, 1, 2, SV_GetServerinfo)??;
            0
        }
        G_ADJUST_AREA_PORTAL_STATE => {
            let ent = rd_ent(vm, args, 1)?;
            SV_AdjustAreaPortalState(&enter(), &ent, ai(2))?;
            0
        }
        G_AREAS_CONNECTED => CM_AreasConnected(ai(1), ai(2))? as isize,

        G_BOT_ALLOCATE_CLIENT => SV_BotAllocateClient(&mut enter()) as isize,
        G_BOT_FREE_CLIENT => {
            SV_BotFreeClient(&mut enter(), ai(1))?;
            0
        }

        G_GET_USERCMD => {
            let cmd = SV_GetUsercmd(&enter(), ai(1))?;
            wr(vm, args, 2, &cmd)?;
            0
        }
        G_GET_ENTITY_TOKEN => {
            let more = counted_io(vm, args, 1, 2, |b| GAME_IMPORTS.GetEntityToken(b))??;
            more as isize
        }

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
        G_SNAPVECTOR => {
            io3(vm, args, 1, |v| Sys_SnapVector(v))?;
            0
        }

        //====================================
        BOTLIB_SETUP => SV_BotLibSetup() as isize,
        BOTLIB_SHUTDOWN => SV_BotLibShutdown() as isize,
        BOTLIB_LIBVAR_SET => bl!(BotLibVarSet, &vms(1)?, &vms(2)?) as isize,
        BOTLIB_LIBVAR_GET => {
            let name = vms(1)?;
            counted_io(vm, args, 2, 3, |b| bl!(BotLibVarGet, &name, b))? as isize
        }

        BOTLIB_PC_ADD_GLOBAL_DEFINE => bl!(PC_AddGlobalDefine, &vms(1)?) as isize,
        BOTLIB_PC_LOAD_SOURCE => bl!(PC_LoadSourceHandle, &vms(1)?) as isize,
        BOTLIB_PC_FREE_SOURCE => bl!(PC_FreeSourceHandle, ai(1)) as isize,
        BOTLIB_PC_READ_TOKEN => io(vm, args, 2, |t: &mut pc_token_t| bl!(PC_ReadTokenHandle, ai(1), t))? as isize,
        BOTLIB_PC_SOURCE_FILE_AND_LINE => pc_source_file_and_line(vm, args)?,

        BOTLIB_START_FRAME => bl!(BotLibStartFrame, vmf_(1)) as isize,
        BOTLIB_LOAD_MAP => bl!(BotLibLoadMap, &vms(1)?) as isize,
        BOTLIB_UPDATENTITY => {
            let ent = rd_opt::<bot_entitystate_t>(vm, args, 2)?;
            bl!(BotLibUpdateEntity, ai(1), ent.as_ref()) as isize
        }
        BOTLIB_TEST => {
            let (parm1, mut parm2, mut parm3) = (vms(2)?, v3(3)?, v3(4)?);
            let r = bl!(Test, ai(1), &parm1, &mut parm2, &mut parm3);
            wr3(vm, args, 3, &parm2)?;
            wr3(vm, args, 4, &parm3)?;
            r as isize
        }

        BOTLIB_GET_SNAPSHOT_ENTITY => SV_BotGetSnapshotEntity(&enter(), ai(1), ai(2)) as isize,
        BOTLIB_GET_CONSOLE_MESSAGE => {
            counted_io(vm, args, 2, 3, |b| SV_BotGetConsoleMessage(&mut enter(), ai(1), b))? as isize
        }
        BOTLIB_USER_COMMAND => {
            let clientNum = ai(1);
            if clientNum >= 0 && clientNum < sv_maxclients.get().integer() {
                let cmd = rd::<usercmd_t>(vm, args, 2)?;
                SV_ClientThink(&mut enter(), clientNum as usize, &cmd)?;
            }
            0
        }

        BOTLIB_AAS_BBOX_AREAS => {
            let (mins, maxs) = (v3(1)?, v3(2)?);
            int_list_io(vm, args, 3, 4, |areas| bl!(AAS_BBoxAreas, &mins, &maxs, areas))? as isize
        }
        BOTLIB_AAS_AREA_INFO => io(vm, args, 2, |i: &mut aas_areainfo_t| bl!(AAS_AreaInfo, ai(1), i))? as isize,
        BOTLIB_AAS_ALTERNATIVE_ROUTE_GOAL => {
            let (start, goal_origin) = (v3(1)?, v3(3)?);
            let n = vm.arg_count(args, 6, ai(7), size_of::<aas_altroutegoal_t>()).max(0) as usize;
            let mut goals = rds::<aas_altroutegoal_t>(vm, args, 6, n)?;
            let r = bl!(AAS_AlternativeRouteGoals, &start, ai(2), &goal_origin, ai(4), ai(5), &mut goals, ai(8));
            wrs(vm, args, 6, &goals)?;
            r as isize
        }
        BOTLIB_AAS_ENTITY_INFO => {
            io(vm, args, 2, |i: &mut aas_entityinfo_t| bl!(AAS_EntityInfo, ai(1), i))?;
            0
        }

        BOTLIB_AAS_INITIALIZED => bl!(AAS_Initialized) as isize,
        BOTLIB_AAS_PRESENCE_TYPE_BOUNDING_BOX => {
            let (mut mins, mut maxs) = (v3(2)?, v3(3)?);
            bl!(AAS_PresenceTypeBoundingBox, ai(1), &mut mins, &mut maxs);
            wr3(vm, args, 2, &mins)?;
            wr3(vm, args, 3, &maxs)?;
            0
        }
        BOTLIB_AAS_TIME => FloatAsInt(bl!(AAS_Time)) as isize,

        BOTLIB_AAS_POINT_AREA_NUM => bl!(AAS_PointAreaNum, &v3(1)?) as isize,
        BOTLIB_AAS_POINT_REACHABILITY_AREA_INDEX => {
            bl!(AAS_PointReachabilityAreaIndex, rd3_opt(vm, args, 1)?.as_ref()) as isize
        }
        BOTLIB_AAS_TRACE_AREAS => {
            // areas, and points (if not NULL), for up to maxareas each
            let (start, end) = (v3(1)?, v3(2)?);
            let maxareas = vm
                .arg_count(args, 3, ai(5), INT)
                .min(vm.arg_count(args, 4, ai(5), VEC3))
                .max(0) as usize;
            let mut areas = vm.arg_ints(args, 3, maxareas)?;
            let mut points: Option<Vec<vec3_t>> = if vm.arg_is_null(args, 4) {
                None
            } else {
                let f = vm.arg_floats(args, 4, maxareas * 3)?;
                Some(f.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
            };
            let r = bl!(AAS_TraceAreas, &start, &end, &mut areas, points.as_deref_mut());
            vm.arg_write_ints(args, 3, &areas)?;
            if let Some(p) = &points {
                let f: Vec<f32> = p.iter().flatten().copied().collect();
                vm.arg_write_floats(args, 4, &f)?;
            }
            r as isize
        }

        BOTLIB_AAS_POINT_CONTENTS => bl!(AAS_PointContents, &v3(1)?) as isize,
        BOTLIB_AAS_NEXT_BSP_ENTITY => bl!(AAS_NextBSPEntity, ai(1)) as isize,
        BOTLIB_AAS_VALUE_FOR_BSP_EPAIR_KEY => {
            let key = vms(2)?;
            counted_io(vm, args, 3, 4, |b| bl!(AAS_ValueForBSPEpairKey, ai(1), &key, b))? as isize
        }
        BOTLIB_AAS_VECTOR_FOR_BSP_EPAIR_KEY => {
            let key = vms(2)?;
            io3(vm, args, 3, |v| bl!(AAS_VectorForBSPEpairKey, ai(1), &key, v))? as isize
        }
        BOTLIB_AAS_FLOAT_FOR_BSP_EPAIR_KEY => {
            let key = vms(2)?;
            io_f32(vm, args, 3, |v| bl!(AAS_FloatForBSPEpairKey, ai(1), &key, v))? as isize
        }
        BOTLIB_AAS_INT_FOR_BSP_EPAIR_KEY => {
            let key = vms(2)?;
            io_int(vm, args, 3, |v| bl!(AAS_IntForBSPEpairKey, ai(1), &key, v))? as isize
        }

        BOTLIB_AAS_AREA_REACHABILITY => bl!(AAS_AreaReachability, ai(1)) as isize,

        BOTLIB_AAS_AREA_TRAVEL_TIME_TO_GOAL_AREA => {
            bl!(AAS_AreaTravelTimeToGoalArea, ai(1), &v3(2)?, ai(3), ai(4)) as isize
        }
        BOTLIB_AAS_ENABLE_ROUTING_AREA => bl!(AAS_EnableRoutingArea, ai(1), ai(2)) as isize,
        BOTLIB_AAS_PREDICT_ROUTE => {
            let origin = v3(3)?;
            io(vm, args, 1, |route: &mut aas_predictroute_t| {
                bl!(
                    AAS_PredictRoute,
                    route,
                    ai(2),
                    &origin,
                    ai(4),
                    ai(5),
                    ai(6),
                    ai(7),
                    ai(8),
                    ai(9),
                    ai(10),
                    ai(11)
                )
            })? as isize
        }

        BOTLIB_AAS_SWIMMING => bl!(AAS_Swimming, &v3(1)?) as isize,
        BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT => {
            let (origin, velocity, cmdmove) = (v3(3)?, v3(6)?, v3(7)?);
            io(vm, args, 1, |mv: &mut aas_clientmove_t| {
                bl!(
                    AAS_PredictClientMovement,
                    mv,
                    ai(2),
                    &origin,
                    ai(4),
                    ai(5),
                    &velocity,
                    &cmdmove,
                    ai(8),
                    ai(9),
                    vmf_(10),
                    ai(11),
                    ai(12),
                    ai(13)
                )
            })? as isize
        }

        BOTLIB_EA_SAY => {
            bl!(EA_Say, ai(1), &vms(2)?);
            0
        }
        BOTLIB_EA_SAY_TEAM => {
            bl!(EA_SayTeam, ai(1), &vms(2)?);
            0
        }
        BOTLIB_EA_COMMAND => {
            bl!(EA_Command, ai(1), &vms(2)?);
            0
        }

        BOTLIB_EA_ACTION => {
            bl!(EA_Action, ai(1), ai(2));
            -1 // the C breaks out of the switch here
        }
        BOTLIB_EA_GESTURE => {
            bl!(EA_Gesture, ai(1));
            0
        }
        BOTLIB_EA_TALK => {
            bl!(EA_Talk, ai(1));
            0
        }
        BOTLIB_EA_ATTACK => {
            bl!(EA_Attack, ai(1));
            0
        }
        BOTLIB_EA_USE => {
            bl!(EA_Use, ai(1));
            0
        }
        BOTLIB_EA_RESPAWN => {
            bl!(EA_Respawn, ai(1));
            0
        }
        BOTLIB_EA_CROUCH => {
            bl!(EA_Crouch, ai(1));
            0
        }
        BOTLIB_EA_MOVE_UP => {
            bl!(EA_MoveUp, ai(1));
            0
        }
        BOTLIB_EA_MOVE_DOWN => {
            bl!(EA_MoveDown, ai(1));
            0
        }
        BOTLIB_EA_MOVE_FORWARD => {
            bl!(EA_MoveForward, ai(1));
            0
        }
        BOTLIB_EA_MOVE_BACK => {
            bl!(EA_MoveBack, ai(1));
            0
        }
        BOTLIB_EA_MOVE_LEFT => {
            bl!(EA_MoveLeft, ai(1));
            0
        }
        BOTLIB_EA_MOVE_RIGHT => {
            bl!(EA_MoveRight, ai(1));
            0
        }

        BOTLIB_EA_SELECT_WEAPON => {
            bl!(EA_SelectWeapon, ai(1), ai(2));
            0
        }
        BOTLIB_EA_JUMP => {
            bl!(EA_Jump, ai(1));
            0
        }
        BOTLIB_EA_DELAYED_JUMP => {
            bl!(EA_DelayedJump, ai(1));
            0
        }
        BOTLIB_EA_MOVE => {
            bl!(EA_Move, ai(1), &v3(2)?, vmf_(3));
            0
        }
        BOTLIB_EA_VIEW => {
            bl!(EA_View, ai(1), &v3(2)?);
            0
        }

        BOTLIB_EA_END_REGULAR => {
            bl!(EA_EndRegular, ai(1), vmf_(2));
            0
        }
        BOTLIB_EA_GET_INPUT => {
            io(vm, args, 3, |input: &mut bot_input_t| bl!(EA_GetInput, ai(1), vmf_(2), input))?;
            0
        }
        BOTLIB_EA_RESET_INPUT => {
            bl!(EA_ResetInput, ai(1));
            0
        }

        BOTLIB_AI_LOAD_CHARACTER => bl!(BotLoadCharacter, &vms(1)?, vmf_(2)) as isize,
        BOTLIB_AI_FREE_CHARACTER => {
            bl!(BotFreeCharacter, ai(1));
            0
        }
        BOTLIB_AI_CHARACTERISTIC_FLOAT => FloatAsInt(bl!(Characteristic_Float, ai(1), ai(2))) as isize,
        BOTLIB_AI_CHARACTERISTIC_BFLOAT => {
            FloatAsInt(bl!(Characteristic_BFloat, ai(1), ai(2), vmf_(3), vmf_(4))) as isize
        }
        BOTLIB_AI_CHARACTERISTIC_INTEGER => bl!(Characteristic_Integer, ai(1), ai(2)) as isize,
        BOTLIB_AI_CHARACTERISTIC_BINTEGER => bl!(Characteristic_BInteger, ai(1), ai(2), ai(3), ai(4)) as isize,
        BOTLIB_AI_CHARACTERISTIC_STRING => {
            counted_io(vm, args, 3, 4, |b| bl!(Characteristic_String, ai(1), ai(2), b))?;
            0
        }

        BOTLIB_AI_ALLOC_CHAT_STATE => bl!(BotAllocChatState) as isize,
        BOTLIB_AI_FREE_CHAT_STATE => {
            bl!(BotFreeChatState, ai(1));
            0
        }
        BOTLIB_AI_QUEUE_CONSOLE_MESSAGE => {
            bl!(BotQueueConsoleMessage, ai(1), ai(2), &vms(3)?);
            0
        }
        BOTLIB_AI_REMOVE_CONSOLE_MESSAGE => {
            bl!(BotRemoveConsoleMessage, ai(1), ai(2));
            0
        }
        BOTLIB_AI_NEXT_CONSOLE_MESSAGE => {
            let head = rd::<ConsoleHead>(vm, args, 2)?;
            let mut cm = bot_consolemessage_t::default();
            cm.handle = head.handle;
            cm.time = head.time;
            cm.type_ = head.type_;
            cm.message = head.message;
            let r = bl!(BotNextConsoleMessage, ai(1), &mut cm);
            let head = ConsoleHead { handle: cm.handle, time: cm.time, type_: cm.type_, message: cm.message };
            wr(vm, args, 2, &head)?;
            r as isize
        }
        BOTLIB_AI_NUM_CONSOLE_MESSAGE => bl!(BotNumConsoleMessages, ai(1)) as isize,
        BOTLIB_AI_INITIAL_CHAT => {
            let (type_, v) = (vms(2)?, (4..=11).map(vso).collect::<ComResult<Vec<_>>>()?);
            bl!(
                BotInitialChat,
                ai(1),
                &type_,
                ai(3),
                v[0].as_deref(),
                v[1].as_deref(),
                v[2].as_deref(),
                v[3].as_deref(),
                v[4].as_deref(),
                v[5].as_deref(),
                v[6].as_deref(),
                v[7].as_deref()
            );
            0
        }
        BOTLIB_AI_NUM_INITIAL_CHATS => bl!(BotNumInitialChats, ai(1), &vms(2)?) as isize,
        BOTLIB_AI_REPLY_CHAT => {
            let (message, v) = (vms(2)?, (5..=12).map(vso).collect::<ComResult<Vec<_>>>()?);
            bl!(
                BotReplyChat,
                ai(1),
                &message,
                ai(3),
                ai(4),
                v[0].as_deref(),
                v[1].as_deref(),
                v[2].as_deref(),
                v[3].as_deref(),
                v[4].as_deref(),
                v[5].as_deref(),
                v[6].as_deref(),
                v[7].as_deref()
            ) as isize
        }
        BOTLIB_AI_CHAT_LENGTH => bl!(BotChatLength, ai(1)) as isize,
        BOTLIB_AI_ENTER_CHAT => {
            bl!(BotEnterChat, ai(1), ai(2), ai(3));
            0
        }
        BOTLIB_AI_GET_CHAT_MESSAGE => {
            counted_io(vm, args, 2, 3, |b| bl!(BotGetChatMessage, ai(1), b))?;
            0
        }
        BOTLIB_AI_STRING_CONTAINS => bl!(StringContains, &vms(1)?, &vms(2)?, ai(3)) as isize,
        BOTLIB_AI_FIND_MATCH => {
            let s = vms(1)?;
            io(vm, args, 2, |m: &mut bot_match_t| bl!(BotFindMatch, &s, m, a(3) as c_ulong))? as isize
        }
        BOTLIB_AI_MATCH_VARIABLE => {
            let m = rd::<bot_match_t>(vm, args, 1)?;
            counted_io(vm, args, 3, 4, |b| bl!(BotMatchVariable, &m, ai(2), b))?;
            0
        }
        BOTLIB_AI_UNIFY_WHITE_SPACES => {
            // in place: it only shortens the string
            let s = vms(1)?;
            let mut buf: Vec<c_char> = s.as_bytes_with_nul().iter().map(|&b| b as c_char).collect();
            bl!(UnifyWhiteSpaces, &mut buf);
            let out: Vec<u8> = buf.iter().map(|&c| c as u8).collect();
            vm.arg_write(args, 1, &out)?;
            0
        }
        BOTLIB_AI_REPLACE_SYNONYMS => {
            replace_synonyms(vm, args)?;
            0
        }
        BOTLIB_AI_LOAD_CHAT_FILE => bl!(BotLoadChatFile, ai(1), &vms(2)?, &vms(3)?) as isize,
        BOTLIB_AI_SET_CHAT_GENDER => {
            bl!(BotSetChatGender, ai(1), ai(2));
            0
        }
        BOTLIB_AI_SET_CHAT_NAME => {
            bl!(BotSetChatName, ai(1), &vms(2)?, ai(3));
            0
        }

        BOTLIB_AI_RESET_GOAL_STATE => {
            bl!(BotResetGoalState, ai(1));
            0
        }
        BOTLIB_AI_RESET_AVOID_GOALS => {
            bl!(BotResetAvoidGoals, ai(1));
            0
        }
        BOTLIB_AI_REMOVE_FROM_AVOID_GOALS => {
            bl!(BotRemoveFromAvoidGoals, ai(1), ai(2));
            0
        }
        BOTLIB_AI_PUSH_GOAL => {
            bl!(BotPushGoal, ai(1), &goal(2)?);
            0
        }
        BOTLIB_AI_POP_GOAL => {
            bl!(BotPopGoal, ai(1));
            0
        }
        BOTLIB_AI_EMPTY_GOAL_STACK => {
            bl!(BotEmptyGoalStack, ai(1));
            0
        }
        BOTLIB_AI_DUMP_AVOID_GOALS => {
            bl!(BotDumpAvoidGoals, ai(1));
            0
        }
        BOTLIB_AI_DUMP_GOAL_STACK => {
            bl!(BotDumpGoalStack, ai(1));
            0
        }
        BOTLIB_AI_GOAL_NAME => {
            counted_io(vm, args, 2, 3, |b| bl!(BotGoalName, ai(1), b))?;
            0
        }
        BOTLIB_AI_GET_TOP_GOAL => io(vm, args, 2, |g: &mut bot_goal_t| bl!(BotGetTopGoal, ai(1), g))? as isize,
        BOTLIB_AI_GET_SECOND_GOAL => io(vm, args, 2, |g: &mut bot_goal_t| bl!(BotGetSecondGoal, ai(1), g))? as isize,
        BOTLIB_AI_CHOOSE_LTG_ITEM => bl!(BotChooseLTGItem, ai(1), &v3(2)?, &inventory(3)?, ai(4)) as isize,
        BOTLIB_AI_CHOOSE_NBG_ITEM => {
            let (origin, inv, ltg) = (v3(2)?, inventory(3)?, rd_opt::<bot_goal_t>(vm, args, 5)?);
            bl!(BotChooseNBGItem, ai(1), &origin, &inv, ai(4), ltg.as_ref(), vmf_(6)) as isize
        }
        BOTLIB_AI_TOUCHING_GOAL => bl!(BotTouchingGoal, &v3(1)?, &goal(2)?) as isize,
        BOTLIB_AI_ITEM_GOAL_IN_VIS_BUT_NOT_VISIBLE => {
            bl!(BotItemGoalInVisButNotVisible, ai(1), &v3(2)?, &v3(3)?, &goal(4)?) as isize
        }
        BOTLIB_AI_GET_LEVEL_ITEM_GOAL => {
            let classname = vms(2)?;
            io(vm, args, 3, |g: &mut bot_goal_t| bl!(BotGetLevelItemGoal, ai(1), &classname, g))? as isize
        }
        BOTLIB_AI_GET_NEXT_CAMP_SPOT_GOAL => {
            io(vm, args, 2, |g: &mut bot_goal_t| bl!(BotGetNextCampSpotGoal, ai(1), g))? as isize
        }
        BOTLIB_AI_GET_MAP_LOCATION_GOAL => {
            let name = vms(1)?;
            io(vm, args, 2, |g: &mut bot_goal_t| bl!(BotGetMapLocationGoal, &name, g))? as isize
        }
        BOTLIB_AI_AVOID_GOAL_TIME => FloatAsInt(bl!(BotAvoidGoalTime, ai(1), ai(2))) as isize,
        BOTLIB_AI_SET_AVOID_GOAL_TIME => {
            bl!(BotSetAvoidGoalTime, ai(1), ai(2), vmf_(3));
            0
        }
        BOTLIB_AI_INIT_LEVEL_ITEMS => {
            bl!(BotInitLevelItems);
            0
        }
        BOTLIB_AI_UPDATE_ENTITY_ITEMS => {
            bl!(BotUpdateEntityItems);
            0
        }
        BOTLIB_AI_LOAD_ITEM_WEIGHTS => bl!(BotLoadItemWeights, ai(1), &vms(2)?) as isize,
        BOTLIB_AI_FREE_ITEM_WEIGHTS => {
            bl!(BotFreeItemWeights, ai(1));
            0
        }
        BOTLIB_AI_INTERBREED_GOAL_FUZZY_LOGIC => {
            bl!(BotInterbreedGoalFuzzyLogic, ai(1), ai(2), ai(3));
            0
        }
        BOTLIB_AI_SAVE_GOAL_FUZZY_LOGIC => {
            bl!(BotSaveGoalFuzzyLogic, ai(1), &vms(2)?);
            0
        }
        BOTLIB_AI_MUTATE_GOAL_FUZZY_LOGIC => {
            bl!(BotMutateGoalFuzzyLogic, ai(1), vmf_(2));
            0
        }
        BOTLIB_AI_ALLOC_GOAL_STATE => bl!(BotAllocGoalState, ai(1)) as isize,
        BOTLIB_AI_FREE_GOAL_STATE => {
            bl!(BotFreeGoalState, ai(1));
            0
        }

        BOTLIB_AI_RESET_MOVE_STATE => {
            bl!(BotResetMoveState, ai(1));
            0
        }
        BOTLIB_AI_ADD_AVOID_SPOT => {
            bl!(BotAddAvoidSpot, ai(1), &v3(2)?, vmf_(3), ai(4));
            0
        }
        BOTLIB_AI_MOVE_TO_GOAL => {
            let g = goal(3)?;
            io(vm, args, 1, |r: &mut bot_moveresult_t| bl!(BotMoveToGoal, r, ai(2), &g, ai(4)))?;
            0
        }
        BOTLIB_AI_MOVE_IN_DIRECTION => bl!(BotMoveInDirection, ai(1), &v3(2)?, vmf_(3), ai(4)) as isize,
        BOTLIB_AI_RESET_AVOID_REACH => {
            bl!(BotResetAvoidReach, ai(1));
            0
        }
        BOTLIB_AI_RESET_LAST_AVOID_REACH => {
            bl!(BotResetLastAvoidReach, ai(1));
            0
        }
        BOTLIB_AI_REACHABILITY_AREA => bl!(BotReachabilityArea, &v3(1)?, ai(2)) as isize,
        BOTLIB_AI_MOVEMENT_VIEW_TARGET => {
            let g = goal(2)?;
            io3(vm, args, 5, |t| bl!(BotMovementViewTarget, ai(1), &g, ai(3), vmf_(4), t))? as isize
        }
        BOTLIB_AI_PREDICT_VISIBLE_POSITION => {
            let (origin, g) = (v3(1)?, goal(3)?);
            io3(vm, args, 5, |t| bl!(BotPredictVisiblePosition, &origin, ai(2), &g, ai(4), t))? as isize
        }
        BOTLIB_AI_ALLOC_MOVE_STATE => bl!(BotAllocMoveState) as isize,
        BOTLIB_AI_FREE_MOVE_STATE => {
            bl!(BotFreeMoveState, ai(1));
            0
        }
        BOTLIB_AI_INIT_MOVE_STATE => {
            bl!(BotInitMoveState, ai(1), &rd::<bot_initmove_t>(vm, args, 2)?);
            0
        }

        BOTLIB_AI_CHOOSE_BEST_FIGHT_WEAPON => {
            bl!(BotChooseBestFightWeapon, ai(1), &inventory(2)?) as isize
        }
        BOTLIB_AI_GET_WEAPON_INFO => {
            io(vm, args, 3, |w: &mut weaponinfo_t| bl!(BotGetWeaponInfo, ai(1), ai(2), w))?;
            0
        }
        BOTLIB_AI_LOAD_WEAPON_WEIGHTS => bl!(BotLoadWeaponWeights, ai(1), &vms(2)?) as isize,
        BOTLIB_AI_ALLOC_WEAPON_STATE => bl!(BotAllocWeaponState) as isize,
        BOTLIB_AI_FREE_WEAPON_STATE => {
            bl!(BotFreeWeaponState, ai(1));
            0
        }
        BOTLIB_AI_RESET_WEAPON_STATE => {
            bl!(BotResetWeaponState, ai(1));
            0
        }

        BOTLIB_AI_GENETIC_PARENTS_AND_CHILD_SELECTION => {
            // the ranks are read only for up to 256 bots
            let n = len(1).min(256);
            let mut ranks = vm.arg_floats(args, 2, n)?;
            let mut p1 = vm.arg_ints(args, 3, 1)?[0];
            let mut p2 = vm.arg_ints(args, 4, 1)?[0];
            let mut child = vm.arg_ints(args, 5, 1)?[0];
            let r = bl!(GeneticParentsAndChildSelection, &mut ranks, &mut p1, &mut p2, &mut child);
            vm.arg_write_floats(args, 2, &ranks)?;
            vm.arg_write_ints(args, 3, &[p1])?;
            vm.arg_write_ints(args, 4, &[p2])?;
            vm.arg_write_ints(args, 5, &[child])?;
            r as isize
        }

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

        TRAP_SIN => FloatAsInt((vmf_(1) as f64).sin() as f32) as isize,

        TRAP_COS => FloatAsInt((vmf_(1) as f64).cos() as f32) as isize,

        TRAP_ATAN2 => FloatAsInt((vmf_(1) as f64).atan2(vmf_(2) as f64) as f32) as isize,

        TRAP_SQRT => FloatAsInt((vmf_(1) as f64).sqrt() as f32) as isize,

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
            io3(vm, args, 1, |dst| PerpendicularVector(dst, &src))?;
            0
        }

        TRAP_FLOOR => FloatAsInt((vmf_(1) as f64).floor() as f32) as isize,

        TRAP_CEIL => FloatAsInt((vmf_(1) as f64).ceil() as f32) as isize,

        _ => {
            // %i reads an int: the C passes the intptr_t, so the low 32 bits
            return com_err!(ERR_DROP as c_int, c!("Bad game system trap: %i"), a(0) as c_int);
        }
    })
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
