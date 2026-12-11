//! sv_game.c: the interface to the game module (native library or QVM):
//! the system calls it makes (`SV_GameSystemCalls`), loading, restarting
//! and shutting it down, and the gentity/svEntity mapping the rest of the
//! server uses.
//!
//! Undefined in the C, stopped at the bound here:
//! - `SV_inPVS`/`SV_inPVSIgnorePortals` read `mask[cluster >> 3]` for the
//!   second point's cluster; for a point outside the map (cluster -1) that
//!   is `mask[-1]`. It is the last byte of the previous cluster's row when
//!   `mask` is past the start of `cm.visibility` (the first point's cluster
//!   is 1 or more on a vised map), and before the allocation otherwise.
//!   Here the in-bounds byte is read as the C reads it; the out-of-bounds
//!   one reads as 0 (not visible: qfalse).
//! - `BOTLIB_USER_COMMAND` indexes `svs.clients[args[1]]` unchecked; a
//!   client number outside `[0, sv_maxclients)` does nothing here.
//! - `TRAP_MEMSET`, `TRAP_MEMCPY`, `TRAP_STRNCPY` with a negative size pass
//!   a huge `size_t` to libc; here they do nothing (TRAP_STRNCPY still
//!   returns its destination).
//! - A bytecode module's pointers are masked into its data segment, but the
//!   C then reads or writes as many bytes there as the call says, past the
//!   segment's end if the module asks (1.32's hole; ioq3 later checked).
//!   Here what the engine reaches through a pointer stops at the end
//!   (qcommon's Vm::arg_block, arg_ptr, arg_string, arg_count): a block
//!   (TRAP_MEMSET/MEMCPY/STRNCPY as ioq3, G_FS_READ/WRITE, every struct or
//!   vector the engine or the botlib writes, G_LOCATE_GAME_DATA's arrays)
//!   or a C string that crosses it is ERR_DROP; a (buffer, size) output
//!   (G_ARGV, the cvar, configstring, userinfo, serverinfo, entity token
//!   and botlib string buffers, G_ENTITIES_IN_BOX's list ...) is cut to
//!   what fits. A fixed-size input the engine or the botlib only reads (a
//!   vector, entity, usercmd, goal, inventory) that crosses it is ERR_DROP
//!   too. A native module's pointers are unchecked.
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

use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_ulong, c_void, CStr};
use std::mem::size_of;
use std::ptr::null_mut;

use q3shared::global::Global;

use q3shared::c;
use q3shared::libc::{atoi, memcpy, memset, strlen, strncpy};
use q3shared::modules::GameExports;
use q3shared::q_math::{vec3_origin, AngleVectors, MatrixMultiply, PerpendicularVector};
use q3shared::q_shared::{COM_Parse, Q_strncpyz};
use q3shared::{c_ftoi, FloatAsInt};
use qcommon::cm::load::{CM_EntityString, CM_InlineModel, CM_ModelBounds};
use qcommon::cm::load::{CM_LeafArea, CM_LeafCluster};
use qcommon::cm::test::{CM_AdjustAreaPortalState, CM_AreasConnected, CM_ClusterPVS, CM_PointLeafnum};
use qcommon::cm::trace::CM_TransformedBoxTrace;
use qcommon::cmd::{Cmd_Argc, Cmd_ArgvBuffer};
use qcommon::common::{Com_Milliseconds, Com_RealTime};
use qcommon::cvar::{
    Cvar_Get, Cvar_InfoString, Cvar_Register, Cvar_Set, Cvar_Update, Cvar_VariableIntegerValue,
    Cvar_VariableStringBuffer, Cvar_VariableValue,
};
use qcommon::files::{FS_FCloseFile, FS_FOpenFileByMode, FS_GetFileList, FS_Read2, FS_Seek, FS_Write};
use qcommon::host::ModuleImports;
use qcommon::vm::{game_exports, vm_call, vm_call_native, vm_create, vm_free, vm_restart, SyscallArgs, Vm};

use crate::engine::{Sys_Milliseconds, Sys_SnapVector};
use crate::state::{state, Server, SvState};
use crate::sv_bot::{
    BotImport_DebugPolygonCreate, BotImport_DebugPolygonDelete, SV_BotAllocateClient, SV_BotFreeClient,
    SV_BotGetConsoleMessage, SV_BotGetSnapshotEntity, SV_BotLibSetup, SV_BotLibShutdown, BOT,
};
use crate::sv_client::{SV_ClientThink, SV_DropClient};
use crate::sv_init::{SV_GetConfigstring, SV_GetUserinfo, SV_SetConfigstring, SV_SetUserinfo};
use crate::sv_main::sv_maxclients;
use crate::sv_world::{
    link_entity, SV_AreaEntities, SV_ClipHandleForEntity, SV_LinkEntity, SV_PointContents, SV_Trace, SV_UnlinkEntity,
};
use q3botlib::be_interface::BotLib;
use q3types::*;

/// The botlib (sv_bot.c's `botlib_export`), from SV_BotInitBotLib on.
pub static BOTLIB: Global<Option<&'static dyn BotLib>> = Global::new(None);

/// The botlib, once SV_BotInitBotLib has loaded it (the C dereferences a
/// NULL `botlib_export` before).
pub(crate) fn botlib() -> &'static dyn BotLib {
    match unsafe { *BOTLIB.get() } {
        Some(b) => b,
        None => panic!("the botlib before SV_BotInitBotLib"),
    }
}

// these functions must be used instead of pointer arithmetic, because
// the game allocates gentities with private information after the server shared part
pub(crate) fn SV_GentityNum(sv: &Server, num: c_int) -> *mut sharedEntity_t {
    (sv.gentities as *mut u8).wrapping_offset(sv.gentitySize.wrapping_mul(num) as isize) as *mut sharedEntity_t
}

pub(crate) fn SV_GameClientNum(sv: &Server, num: c_int) -> *mut playerState_t {
    (sv.gameClients as *mut u8).wrapping_offset(sv.gameClientSize.wrapping_mul(num) as isize) as *mut playerState_t
}

/// SV_SvEntityForGentity, as the svEntities index.
pub(crate) unsafe fn sv_entity_num(gEnt: *mut sharedEntity_t) -> ComResult<usize> {
    if gEnt.is_null() || (*gEnt).s.number < 0 || (*gEnt).s.number >= MAX_GENTITIES {
        return com_err!(ERR_DROP as c_int, c!("SV_SvEntityForGentity: bad gEnt"));
    }
    Ok((*gEnt).s.number as usize)
}

/// Sends a command string to a client
pub(crate) unsafe fn SV_GameSendServerCommand(clientNum: c_int, text: *const c_char) -> ComResult<()> {
    if clientNum == -1 {
        SV_SendServerCommand!(None, c!("%s"), text)?;
    } else {
        if clientNum < 0 || clientNum >= sv_maxclients.get().integer() {
            return Ok(());
        }
        SV_SendServerCommand!(Some(clientNum as usize), c!("%s"), text)?;
    }
    Ok(())
}

/// Disconnects the client with a message
pub(crate) unsafe fn SV_GameDropClient(clientNum: c_int, reason: *const c_char) -> ComResult<()> {
    if clientNum < 0 || clientNum >= sv_maxclients.get().integer() {
        return Ok(());
    }
    SV_DropClient(clientNum as usize, reason)?;
    Ok(())
}

/// sets mins and maxs for inline bmodels
pub(crate) unsafe fn SV_SetBrushModel(ent: *mut sharedEntity_t, name: *const c_char) -> ComResult<()> {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];

    if name.is_null() {
        return com_err!(ERR_DROP as c_int, c!("SV_SetBrushModel: NULL"));
    }

    if *name != b'*' as c_char {
        return com_err!(ERR_DROP as c_int, c!("SV_SetBrushModel: %s isn't a brush model"), name);
    }

    (*ent).s.modelindex = atoi(name.add(1));

    let h = CM_InlineModel((*ent).s.modelindex)?;
    CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr())?;
    (*ent).r.mins = mins;
    (*ent).r.maxs = maxs;
    (*ent).r.bmodel = 1;

    (*ent).r.contents = -1; // we don't know exactly what is in the brushes

    link_entity(state(), ent)?; // FIXME: remove;
    Ok(())
}

/// `mask[cluster >> 3] & (1 << (cluster & 7))`, with `mask[-1]` read only
/// where it is inside cm.visibility (see the module doc).
unsafe fn pvs_bit(mask: *const byte, cluster: c_int) -> bool {
    let index = (cluster >> 3) as isize;
    if index < 0 && (mask as usize) < (CM_ClusterPVS(-1) as usize).wrapping_add((-index) as usize) {
        return false;
    }
    (*mask.offset(index) as c_int) & (1 << (cluster & 7)) != 0
}

/// Also checks portalareas so that doors block sight
pub(crate) unsafe fn SV_inPVS(p1: *const f32, p2: *const f32) -> ComResult<c_int> {
    let mut leafnum = CM_PointLeafnum(p1);
    let mut cluster = CM_LeafCluster(leafnum)?;
    let area1 = CM_LeafArea(leafnum)?;
    let mask = CM_ClusterPVS(cluster);

    leafnum = CM_PointLeafnum(p2);
    cluster = CM_LeafCluster(leafnum)?;
    let area2 = CM_LeafArea(leafnum)?;
    if !mask.is_null() && !pvs_bit(mask, cluster) {
        return Ok(0);
    }
    if CM_AreasConnected(area1, area2)? == 0 {
        return Ok(0); // a door blocks sight
    }
    Ok(1)
}

/// Does NOT check portalareas
pub(crate) unsafe fn SV_inPVSIgnorePortals(p1: *const f32, p2: *const f32) -> ComResult<c_int> {
    let mut leafnum = CM_PointLeafnum(p1);
    let mut cluster = CM_LeafCluster(leafnum)?;
    let _area1 = CM_LeafArea(leafnum)?;
    let mask = CM_ClusterPVS(cluster);

    leafnum = CM_PointLeafnum(p2);
    cluster = CM_LeafCluster(leafnum)?;
    let _area2 = CM_LeafArea(leafnum)?;

    if !mask.is_null() && !pvs_bit(mask, cluster) {
        return Ok(0);
    }

    Ok(1)
}

pub(crate) unsafe fn SV_AdjustAreaPortalState(ent: *mut sharedEntity_t, open: c_int) -> ComResult<()> {
    let svEnt = &state().sv.svEntities[sv_entity_num(ent)?];
    if svEnt.areanum2 == -1 {
        return Ok(());
    }
    CM_AdjustAreaPortalState(svEnt.areanum, svEnt.areanum2, open)?;
    Ok(())
}

pub(crate) unsafe fn SV_EntityContact(
    mins: *mut f32,
    maxs: *mut f32,
    gEnt: *const sharedEntity_t,
    capsule: c_int,
) -> ComResult<c_int> {
    let mut trace: trace_t = std::mem::zeroed();

    // check for exact collision
    let origin = (*gEnt).r.currentOrigin.as_ptr();
    let angles = (*gEnt).r.currentAngles.as_ptr();

    let ch = SV_ClipHandleForEntity(gEnt)?;
    CM_TransformedBoxTrace(
        &mut trace,
        vec3_origin.as_ptr(),
        vec3_origin.as_ptr(),
        mins,
        maxs,
        ch,
        -1,
        origin,
        angles,
        capsule,
    )?;

    Ok(trace.startsolid as c_int)
}

pub(crate) unsafe fn SV_GetServerinfo(buffer: *mut c_char, bufferSize: c_int) -> ComResult<()> {
    if bufferSize < 1 {
        return com_err!(ERR_DROP as c_int, c!("SV_GetServerinfo: bufferSize == %i"), bufferSize);
    }
    Q_strncpyz(buffer, Cvar_InfoString(CVAR_SERVERINFO), bufferSize);
    Ok(())
}

pub unsafe fn SV_LocateGameData(
    gEnts: *mut sharedEntity_t,
    numGEntities: c_int,
    sizeofGEntity_t: c_int,
    clients: *mut playerState_t,
    sizeofGameClient: c_int,
) {
    let sv = &mut state().sv;
    sv.gentities = gEnts;
    sv.gentitySize = sizeofGEntity_t;
    sv.num_entities = numGEntities;

    sv.gameClients = clients;
    sv.gameClientSize = sizeofGameClient;
}

pub(crate) unsafe fn SV_GetUsercmd(clientNum: c_int, cmd: *mut usercmd_t) -> ComResult<()> {
    if clientNum < 0 || clientNum >= sv_maxclients.get().integer() {
        return com_err!(ERR_DROP as c_int, c!("SV_GetUsercmd: bad clientNum:%i"), clientNum);
    }
    *cmd = state().svs.clients[clientNum as usize].lastUsercmd;
    Ok(())
}

//==============================================

/// VMF: a float passed in the low 32 bits of the argument.
#[inline]
fn vmf(x: isize) -> f32 {
    f32::from_bits(x as c_int as u32)
}

/// A system call argument as the botlib's (safe) parameter type, which the
/// call's context picks: a number (`isize`) as the C's int, a pointer into
/// the module's memory (`*mut T`) as a reference, a NULL-able one as an
/// `Option`, a C string as `&CStr`, a (pointer, count) pair as a slice.
/// A NULL for a parameter that takes no NULL is ERR_DROP (the C botlib
/// dereferenced it).
trait Conv<S>: Sized {
    unsafe fn conv(s: S) -> ComResult<Self>;
}

/// A pointer argument of any type
trait RawPtr: Copy {
    fn raw(self) -> *mut u8;
}

impl<X> RawPtr for *mut X {
    fn raw(self) -> *mut u8 {
        self as *mut u8
    }
}

unsafe fn cv<S, T: Conv<S>>(s: S) -> ComResult<T> {
    T::conv(s)
}

fn null_arg<T>() -> ComResult<T> {
    com_err!(ERR_DROP as c_int, c!("botlib system call: NULL pointer argument"))
}

impl Conv<isize> for c_int {
    unsafe fn conv(s: isize) -> ComResult<Self> {
        Ok(s as c_int)
    }
}

impl Conv<isize> for c_ulong {
    unsafe fn conv(s: isize) -> ComResult<Self> {
        Ok(s as c_ulong)
    }
}

impl Conv<f32> for f32 {
    unsafe fn conv(s: f32) -> ComResult<Self> {
        Ok(s)
    }
}

impl<'a, T, S: RawPtr> Conv<S> for &'a T {
    unsafe fn conv(s: S) -> ComResult<Self> {
        match s.raw() as *const T {
            p if p.is_null() => null_arg(),
            p => Ok(&*p),
        }
    }
}

impl<'a, T, S: RawPtr> Conv<S> for &'a mut T {
    unsafe fn conv(s: S) -> ComResult<Self> {
        match s.raw() as *mut T {
            p if p.is_null() => null_arg(),
            p => Ok(&mut *p),
        }
    }
}

impl<'a, T, S: RawPtr> Conv<S> for Option<&'a T> {
    unsafe fn conv(s: S) -> ComResult<Self> {
        Ok((s.raw() as *const T).as_ref())
    }
}

impl<'a, S: RawPtr> Conv<S> for &'a CStr {
    unsafe fn conv(s: S) -> ComResult<Self> {
        match s.raw() as *const c_char {
            p if p.is_null() => null_arg(),
            p => Ok(CStr::from_ptr(p)),
        }
    }
}

impl<'a, S: RawPtr> Conv<S> for Option<&'a CStr> {
    unsafe fn conv(s: S) -> ComResult<Self> {
        match s.raw() as *const c_char {
            p if p.is_null() => Ok(None),
            p => Ok(Some(CStr::from_ptr(p))),
        }
    }
}

/// the bot's inventory, `int inventory[MAX_ITEMS]`
impl<'a, T, const N: usize> Conv<*mut [T; N]> for &'a [T] {
    unsafe fn conv(s: *mut [T; N]) -> ComResult<Self> {
        match s.as_ref() {
            None => null_arg(),
            Some(a) => Ok(a),
        }
    }
}

/// an output buffer and its count (nothing for a count of 0 or less)
impl<'a, T, S: RawPtr> Conv<(S, c_int)> for &'a mut [T] {
    unsafe fn conv((p, n): (S, c_int)) -> ComResult<Self> {
        match (p.raw() as *mut T, n) {
            (_, ..=0) => Ok(&mut []),
            (p, _) if p.is_null() => null_arg(),
            (p, n) => Ok(std::slice::from_raw_parts_mut(p, n as usize)),
        }
    }
}

impl<'a, T, S: RawPtr> Conv<(S, c_int)> for Option<&'a mut [T]> {
    unsafe fn conv((p, n): (S, c_int)) -> ComResult<Self> {
        match (p.raw() as *mut T, n) {
            (p, _) if p.is_null() => Ok(None),
            (_, ..=0) => Ok(Some(&mut [])),
            (p, n) => Ok(Some(std::slice::from_raw_parts_mut(p, n as usize))),
        }
    }
}

/// Calls a botlib export, each argument converted to the parameter's type
/// ([`Conv`]).
macro_rules! bl {
    ($f:ident $(, $a:expr)* $(,)?) => {
        botlib().$f($(cv($a)?),*)
    };
}

/// The bytes the botlib writes through its struct pointers into the
/// game's memory: the structs' sizes (be_aas.h, be_ai_*.h).
mod botlib_sizes {
    use q3types::*;
    use std::mem::{offset_of, size_of};
    pub const AAS_ENTITYINFO: usize = size_of::<aas_entityinfo_t>();
    pub const AAS_AREAINFO: usize = size_of::<aas_areainfo_t>();
    pub const AAS_ALTROUTEGOAL: usize = size_of::<aas_altroutegoal_t>();
    pub const AAS_PREDICTROUTE: usize = size_of::<aas_predictroute_t>();
    pub const AAS_CLIENTMOVE: usize = size_of::<aas_clientmove_t>();
    /// BotNextConsoleMessage copies up to the end of `message`, not the
    /// list links (whose size differs between the QVM and the engine)
    pub const BOT_CONSOLEMESSAGE: usize =
        offset_of!(bot_consolemessage_t, message) + size_of::<[std::ffi::c_char; MAX_MESSAGE_SIZE as usize]>();
    pub const BOT_MATCH: usize = size_of::<bot_match_t>();
    pub const BOT_GOAL: usize = size_of::<bot_goal_t>();
    pub const BOT_MOVERESULT: usize = size_of::<bot_moveresult_t>();
    pub const WEAPONINFO: usize = size_of::<weaponinfo_t>();
    /// MAX_MESSAGE_SIZE: the most BotReplaceSynonyms makes of a string
    pub const MESSAGE: usize = MAX_MESSAGE_SIZE as usize;
}

/// PC_SourceFileAndLine for a bytecode module: the name goes through a
/// buffer of the botlib's size (its source filename[1024]), and only what
/// it wrote (up to the NUL) is checked against the segment and copied in.
unsafe fn pc_source_file_and_line(vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let mut name = [0 as c_char; 1024];
    let mut line: c_int = 0;
    let r = botlib().PC_SourceFileAndLine(args[1] as c_int, &mut name, &mut line);
    if r != 0 {
        let n = strlen(name.as_ptr()) + 1;
        memcpy(vm.arg_block(args, 2, n)?, name.as_ptr() as *const c_void, n);
        *(vm.arg_block(args, 3, size_of::<c_int>())? as *mut c_int) = line;
    }
    Ok(r as isize)
}

/// BotReplaceSynonyms lengthens the string in place, up to MAX_MESSAGE_SIZE
/// bytes with its terminator. The botlib works in a buffer of that size
/// (more if the string is longer), and what fits before the end of a
/// bytecode module's segment is copied back, cut and terminated at the end.
unsafe fn replace_synonyms(vm: &Vm, args: &SyscallArgs) -> ComResult<()> {
    let s = vm.arg_string(args, 1, usize::MAX)?;
    if s.is_null() {
        return null_arg();
    }
    let len = strlen(s) + 1;
    let mut buf = vec![0 as c_char; len.max(botlib_sizes::MESSAGE)];
    memcpy(buf.as_mut_ptr() as *mut c_void, s as *const c_void, len);
    botlib().BotReplaceSynonyms(&mut buf, args[2] as _);
    let mut n = strlen(buf.as_ptr()) + 1;
    if let Some(room) = vm.arg_room(args, 1) {
        n = n.min(room);
    }
    memcpy(s as *mut c_void, buf.as_ptr() as *const c_void, n);
    *s.add(n - 1) = 0;
    Ok(())
}

/// The module is making a system call.
///
/// Pointer arguments: `v3`, `goal`, `inventory` and `vm.arg_ptr::<T>` for
/// what the engine reads a fixed size of, `vms` for a C string it reads (its NUL must come before the segment's
/// end), `out(i, len)` for `len` bytes it writes (or reads, with an
/// explicit length): past the end of a bytecode module's data segment
/// these are ERR_DROP. `cnt(i, k, size)` is the count args[k] of `size`
/// byte elements of the output buffer args[i] (`vbuf`), cut to what fits.
pub unsafe fn SV_GameSystemCalls(vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    use botlib_sizes::*;
    let a = |i: usize| args[i];
    // a fixed-size input the engine reads (bounds-checked; NULL passes):
    // a vec3, or a `T` (vm.arg_ptr::<T>)
    let v3 = |i: usize| vm.arg_ptr::<vec3_t>(args, i).map(|p| p as *mut f32);
    let goal = |i: usize| vm.arg_ptr::<bot_goal_t>(args, i);
    // the bot's inventory: ai_main.h's int inventory[MAX_ITEMS] (256)
    let inventory = |i: usize| vm.arg_ptr::<[c_int; 256]>(args, i);
    // an output buffer whose element count `cnt` cuts to what fits
    let vbuf = |i: usize| vm.arg_raw(args[i]);
    let vms = |i: usize| vm.arg_string(args, i, usize::MAX);
    let out = |i: usize, len: usize| vm.arg_block(args, i, len);
    let cnt = |i: usize, k: usize, size: usize| vm.arg_count(args, i, args[k] as c_int, size);
    // a length argument, as the bytes it covers (none if negative)
    let len = |k: usize| (args[k] as c_int).max(0) as usize;
    let vmf_ = |i: usize| vmf(args[i]);
    const VEC3: usize = size_of::<vec3_t>();
    const INT: usize = size_of::<c_int>();

    // the C switches on the whole intptr_t: a number outside the enums'
    // 32-bit range matches no case
    let n = a(0);
    let callnum = if n as u32 as isize == n { n as u32 } else { u32::MAX };
    Ok(match callnum {
        G_PRINT => {
            let s = vms(1)?;
            com_printf!(c!("%s"), s);
            0
        }
        G_ERROR => {
            let s = vms(1)?;
            return com_err!(ERR_DROP as c_int, c!("%s"), s);
        }
        G_MILLISECONDS => Sys_Milliseconds() as isize,
        G_CVAR_REGISTER => {
            Cvar_Register(out(1, size_of::<vmCvar_t>())? as _, vms(2)?, vms(3)?, a(4) as c_int)?;
            0
        }
        G_CVAR_UPDATE => {
            Cvar_Update(out(1, size_of::<vmCvar_t>())? as _)?;
            0
        }
        G_CVAR_SET => {
            Cvar_Set(vms(1)?, vms(2)?)?;
            0
        }
        G_CVAR_VARIABLE_INTEGER_VALUE => Cvar_VariableIntegerValue(vms(1)?) as isize,
        G_CVAR_VARIABLE_STRING_BUFFER => {
            Cvar_VariableStringBuffer(vms(1)?, vbuf(2) as _, cnt(2, 3, 1));
            0
        }
        G_ARGC => Cmd_Argc() as isize,
        G_ARGV => {
            Cmd_ArgvBuffer(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1));
            0
        }
        G_SEND_CONSOLE_COMMAND => {
            qcommon::cmd::cbuf_execute_text(a(1) as c_int, vms(2)?)?;
            0
        }

        G_FS_FOPEN_FILE => FS_FOpenFileByMode(vms(1)?, out(2, INT)? as _, a(3) as fsMode_t)? as isize,
        G_FS_READ => {
            FS_Read2(out(1, len(2))?, a(2) as c_int, a(3) as _)?;
            0
        }
        G_FS_WRITE => {
            FS_Write(out(1, len(2))?, a(2) as c_int, a(3) as _)?;
            0
        }
        G_FS_FCLOSE_FILE => {
            FS_FCloseFile(a(1) as _)?;
            0
        }
        G_FS_GETFILELIST => FS_GetFileList(vms(1)?, vms(2)?, vbuf(3) as _, cnt(3, 4, 1))? as isize,
        G_FS_SEEK => FS_Seek(a(1) as _, a(2) as _, a(3) as c_int)? as isize,

        G_LOCATE_GAME_DATA => {
            // the server reaches entities up to numGEntities, and any
            // number below MAX_GENTITIES the game names (a trace's pass
            // entity, a client's), and game clients up to sv_maxclients,
            // each through the module's struct size (the game's arrays are
            // MAX_GENTITIES and MAX_CLIENTS long)
            let maxclients = sv_maxclients.get().integer();
            let array = |num: c_int, stride: c_int, elem: usize| match num {
                ..=0 => 0,
                _ if (stride as usize) < elem || stride < 0 => usize::MAX,
                _ => (num as usize - 1) * stride as usize + elem,
            };
            let gents = out(1, array((a(2) as c_int).max(MAX_GENTITIES), a(3) as c_int, size_of::<sharedEntity_t>()))?;
            let clients = out(4, array(maxclients, a(5) as c_int, size_of::<playerState_t>()))?;
            SV_LocateGameData(gents as _, a(2) as c_int, a(3) as c_int, clients as _, a(5) as c_int);
            0
        }
        G_DROP_CLIENT => {
            SV_GameDropClient(a(1) as c_int, vms(2)?)?;
            0
        }
        G_SEND_SERVER_COMMAND => {
            SV_GameSendServerCommand(a(1) as c_int, vms(2)?)?;
            0
        }
        G_LINKENTITY => {
            SV_LinkEntity(out(1, size_of::<sharedEntity_t>())? as _)?;
            0
        }
        G_UNLINKENTITY => {
            SV_UnlinkEntity(out(1, size_of::<sharedEntity_t>())? as _)?;
            0
        }
        G_ENTITIES_IN_BOX => SV_AreaEntities(v3(1)? as _, v3(2)? as _, vbuf(3) as _, cnt(3, 4, INT)) as isize,
        G_ENTITY_CONTACT => {
            SV_EntityContact(v3(1)? as _, v3(2)? as _, vm.arg_ptr::<sharedEntity_t>(args, 3)?, /*int capsule*/ 0)?
                as isize
        }
        G_ENTITY_CONTACTCAPSULE => {
            SV_EntityContact(v3(1)? as _, v3(2)? as _, vm.arg_ptr::<sharedEntity_t>(args, 3)?, /*int capsule*/ 1)?
                as isize
        }
        G_TRACE => {
            let results = out(1, size_of::<trace_t>())?;
            SV_Trace(
                results as _,
                v3(2)? as _,
                v3(3)? as _,
                v3(4)? as _,
                v3(5)? as _,
                a(6) as c_int,
                a(7) as c_int,
                /*int capsule*/ 0,
            )?;
            0
        }
        G_TRACECAPSULE => {
            let results = out(1, size_of::<trace_t>())?;
            SV_Trace(
                results as _,
                v3(2)? as _,
                v3(3)? as _,
                v3(4)? as _,
                v3(5)? as _,
                a(6) as c_int,
                a(7) as c_int,
                /*int capsule*/ 1,
            )?;
            0
        }
        G_POINT_CONTENTS => SV_PointContents(v3(1)? as _, a(2) as c_int)? as isize,
        G_SET_BRUSH_MODEL => {
            SV_SetBrushModel(out(1, size_of::<sharedEntity_t>())? as _, vms(2)?)?;
            0
        }
        G_IN_PVS => SV_inPVS(v3(1)? as _, v3(2)? as _)? as isize,
        G_IN_PVS_IGNORE_PORTALS => SV_inPVSIgnorePortals(v3(1)? as _, v3(2)? as _)? as isize,

        G_SET_CONFIGSTRING => {
            SV_SetConfigstring(a(1) as c_int, vms(2)?)?;
            0
        }
        G_GET_CONFIGSTRING => {
            SV_GetConfigstring(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1))?;
            0
        }
        G_SET_USERINFO => {
            SV_SetUserinfo(a(1) as c_int, vms(2)?)?;
            0
        }
        G_GET_USERINFO => {
            SV_GetUserinfo(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1))?;
            0
        }
        G_GET_SERVERINFO => {
            SV_GetServerinfo(vbuf(1) as _, cnt(1, 2, 1))?;
            0
        }
        G_ADJUST_AREA_PORTAL_STATE => {
            SV_AdjustAreaPortalState(vm.arg_ptr::<sharedEntity_t>(args, 1)?, a(2) as c_int)?;
            0
        }
        G_AREAS_CONNECTED => CM_AreasConnected(a(1) as c_int, a(2) as c_int)? as isize,

        G_BOT_ALLOCATE_CLIENT => SV_BotAllocateClient() as isize,
        G_BOT_FREE_CLIENT => {
            SV_BotFreeClient(a(1) as c_int)?;
            0
        }

        G_GET_USERCMD => {
            SV_GetUsercmd(a(1) as c_int, out(2, size_of::<usercmd_t>())? as _)?;
            0
        }
        G_GET_ENTITY_TOKEN => {
            let sv = &mut state().sv;
            let s = COM_Parse(&mut sv.entityParsePoint);
            Q_strncpyz(vbuf(1) as _, s, cnt(1, 2, 1));
            if sv.entityParsePoint.is_null() && *s == 0 {
                0
            } else {
                1
            }
        }

        G_DEBUG_POLYGON_CREATE => {
            if (a(2) as c_int) < 0 {
                0 // the C overruns points[128]: see sv_bot.rs
            } else {
                let points = out(3, len(2) * VEC3)? as *const vec3_t;
                BotImport_DebugPolygonCreate(a(1) as c_int, std::slice::from_raw_parts(points, len(2))) as isize
            }
        }
        G_DEBUG_POLYGON_DELETE => {
            BotImport_DebugPolygonDelete(a(1) as c_int);
            0
        }
        G_REAL_TIME => Com_RealTime(out(1, size_of::<qtime_t>())? as _) as isize,
        G_SNAPVECTOR => {
            Sys_SnapVector(out(1, VEC3)? as _);
            0
        }

        //====================================
        BOTLIB_SETUP => SV_BotLibSetup() as isize,
        BOTLIB_SHUTDOWN => SV_BotLibShutdown() as isize,
        BOTLIB_LIBVAR_SET => bl!(BotLibVarSet, vms(1)?, vms(2)?) as isize,
        BOTLIB_LIBVAR_GET => bl!(BotLibVarGet, vms(1)?, (vbuf(2), cnt(2, 3, 1))) as isize,

        BOTLIB_PC_ADD_GLOBAL_DEFINE => bl!(PC_AddGlobalDefine, vms(1)?) as isize,
        BOTLIB_PC_LOAD_SOURCE => bl!(PC_LoadSourceHandle, vms(1)?) as isize,
        BOTLIB_PC_FREE_SOURCE => bl!(PC_FreeSourceHandle, a(1)) as isize,
        BOTLIB_PC_READ_TOKEN => bl!(PC_ReadTokenHandle, a(1), out(2, size_of::<pc_token_t>())?) as isize,
        BOTLIB_PC_SOURCE_FILE_AND_LINE => pc_source_file_and_line(vm, args)?,

        BOTLIB_START_FRAME => bl!(BotLibStartFrame, vmf_(1)) as isize,
        BOTLIB_LOAD_MAP => bl!(BotLibLoadMap, vms(1)?) as isize,
        BOTLIB_UPDATENTITY => bl!(BotLibUpdateEntity, a(1), vm.arg_ptr::<bot_entitystate_t>(args, 2)?) as isize,
        BOTLIB_TEST => bl!(Test, a(1), vms(2)?, v3(3)?, v3(4)?) as isize,

        BOTLIB_GET_SNAPSHOT_ENTITY => SV_BotGetSnapshotEntity(a(1) as c_int, a(2) as c_int) as isize,
        BOTLIB_GET_CONSOLE_MESSAGE => SV_BotGetConsoleMessage(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1)) as isize,
        BOTLIB_USER_COMMAND => {
            let clientNum = a(1) as c_int;
            if clientNum >= 0 && clientNum < sv_maxclients.get().integer() {
                SV_ClientThink(clientNum as usize, vm.arg_ptr::<usercmd_t>(args, 2)?)?;
            }
            0
        }

        BOTLIB_AAS_BBOX_AREAS => bl!(AAS_BBoxAreas, v3(1)?, v3(2)?, (vbuf(3), cnt(3, 4, INT))) as isize,
        BOTLIB_AAS_AREA_INFO => bl!(AAS_AreaInfo, a(1), out(2, AAS_AREAINFO)?) as isize,
        BOTLIB_AAS_ALTERNATIVE_ROUTE_GOAL => {
            bl!(AAS_AlternativeRouteGoals, v3(1)?, a(2), v3(3)?, a(4), a(5), (vbuf(6), cnt(6, 7, AAS_ALTROUTEGOAL)), a(8))
                as isize
        }
        BOTLIB_AAS_ENTITY_INFO => {
            bl!(AAS_EntityInfo, a(1), out(2, AAS_ENTITYINFO)?);
            0
        }

        BOTLIB_AAS_INITIALIZED => bl!(AAS_Initialized) as isize,
        BOTLIB_AAS_PRESENCE_TYPE_BOUNDING_BOX => {
            bl!(AAS_PresenceTypeBoundingBox, a(1), out(2, VEC3)?, out(3, VEC3)?);
            0
        }
        BOTLIB_AAS_TIME => FloatAsInt(bl!(AAS_Time)) as isize,

        BOTLIB_AAS_POINT_AREA_NUM => bl!(AAS_PointAreaNum, v3(1)?) as isize,
        BOTLIB_AAS_POINT_REACHABILITY_AREA_INDEX => bl!(AAS_PointReachabilityAreaIndex, v3(1)?) as isize,
        BOTLIB_AAS_TRACE_AREAS => {
            // areas, and points (if not NULL), for up to maxareas each
            let maxareas = cnt(3, 5, INT).min(cnt(4, 5, VEC3));
            bl!(AAS_TraceAreas, v3(1)?, v3(2)?, (vbuf(3), maxareas), (vbuf(4), maxareas)) as isize
        }

        BOTLIB_AAS_POINT_CONTENTS => bl!(AAS_PointContents, v3(1)?) as isize,
        BOTLIB_AAS_NEXT_BSP_ENTITY => bl!(AAS_NextBSPEntity, a(1)) as isize,
        BOTLIB_AAS_VALUE_FOR_BSP_EPAIR_KEY => {
            bl!(AAS_ValueForBSPEpairKey, a(1), vms(2)?, (vbuf(3), cnt(3, 4, 1))) as isize
        }
        BOTLIB_AAS_VECTOR_FOR_BSP_EPAIR_KEY => bl!(AAS_VectorForBSPEpairKey, a(1), vms(2)?, out(3, VEC3)?) as isize,
        BOTLIB_AAS_FLOAT_FOR_BSP_EPAIR_KEY => bl!(AAS_FloatForBSPEpairKey, a(1), vms(2)?, out(3, INT)?) as isize,
        BOTLIB_AAS_INT_FOR_BSP_EPAIR_KEY => bl!(AAS_IntForBSPEpairKey, a(1), vms(2)?, out(3, INT)?) as isize,

        BOTLIB_AAS_AREA_REACHABILITY => bl!(AAS_AreaReachability, a(1)) as isize,

        BOTLIB_AAS_AREA_TRAVEL_TIME_TO_GOAL_AREA => {
            bl!(AAS_AreaTravelTimeToGoalArea, a(1), v3(2)?, a(3), a(4)) as isize
        }
        BOTLIB_AAS_ENABLE_ROUTING_AREA => bl!(AAS_EnableRoutingArea, a(1), a(2)) as isize,
        BOTLIB_AAS_PREDICT_ROUTE => bl!(
            AAS_PredictRoute,
            out(1, AAS_PREDICTROUTE)?,
            a(2),
            v3(3)?,
            a(4),
            a(5),
            a(6),
            a(7),
            a(8),
            a(9),
            a(10),
            a(11)
        ) as isize,

        BOTLIB_AAS_SWIMMING => bl!(AAS_Swimming, v3(1)?) as isize,
        BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT => bl!(
            AAS_PredictClientMovement,
            out(1, AAS_CLIENTMOVE)?,
            a(2),
            v3(3)?,
            a(4),
            a(5),
            v3(6)?,
            v3(7)?,
            a(8),
            a(9),
            vmf_(10),
            a(11),
            a(12),
            a(13)
        ) as isize,

        BOTLIB_EA_SAY => {
            bl!(EA_Say, a(1), vms(2)?);
            0
        }
        BOTLIB_EA_SAY_TEAM => {
            bl!(EA_SayTeam, a(1), vms(2)?);
            0
        }
        BOTLIB_EA_COMMAND => {
            bl!(EA_Command, a(1), vms(2)?);
            0
        }

        BOTLIB_EA_ACTION => {
            bl!(EA_Action, a(1), a(2));
            -1 // the C breaks out of the switch here
        }
        BOTLIB_EA_GESTURE => {
            bl!(EA_Gesture, a(1));
            0
        }
        BOTLIB_EA_TALK => {
            bl!(EA_Talk, a(1));
            0
        }
        BOTLIB_EA_ATTACK => {
            bl!(EA_Attack, a(1));
            0
        }
        BOTLIB_EA_USE => {
            bl!(EA_Use, a(1));
            0
        }
        BOTLIB_EA_RESPAWN => {
            bl!(EA_Respawn, a(1));
            0
        }
        BOTLIB_EA_CROUCH => {
            bl!(EA_Crouch, a(1));
            0
        }
        BOTLIB_EA_MOVE_UP => {
            bl!(EA_MoveUp, a(1));
            0
        }
        BOTLIB_EA_MOVE_DOWN => {
            bl!(EA_MoveDown, a(1));
            0
        }
        BOTLIB_EA_MOVE_FORWARD => {
            bl!(EA_MoveForward, a(1));
            0
        }
        BOTLIB_EA_MOVE_BACK => {
            bl!(EA_MoveBack, a(1));
            0
        }
        BOTLIB_EA_MOVE_LEFT => {
            bl!(EA_MoveLeft, a(1));
            0
        }
        BOTLIB_EA_MOVE_RIGHT => {
            bl!(EA_MoveRight, a(1));
            0
        }

        BOTLIB_EA_SELECT_WEAPON => {
            bl!(EA_SelectWeapon, a(1), a(2));
            0
        }
        BOTLIB_EA_JUMP => {
            bl!(EA_Jump, a(1));
            0
        }
        BOTLIB_EA_DELAYED_JUMP => {
            bl!(EA_DelayedJump, a(1));
            0
        }
        BOTLIB_EA_MOVE => {
            bl!(EA_Move, a(1), v3(2)?, vmf_(3));
            0
        }
        BOTLIB_EA_VIEW => {
            bl!(EA_View, a(1), v3(2)?);
            0
        }

        BOTLIB_EA_END_REGULAR => {
            bl!(EA_EndRegular, a(1), vmf_(2));
            0
        }
        BOTLIB_EA_GET_INPUT => {
            bl!(EA_GetInput, a(1), vmf_(2), out(3, size_of::<bot_input_t>())?);
            0
        }
        BOTLIB_EA_RESET_INPUT => {
            bl!(EA_ResetInput, a(1));
            0
        }

        BOTLIB_AI_LOAD_CHARACTER => bl!(BotLoadCharacter, vms(1)?, vmf_(2)) as isize,
        BOTLIB_AI_FREE_CHARACTER => {
            bl!(BotFreeCharacter, a(1));
            0
        }
        BOTLIB_AI_CHARACTERISTIC_FLOAT => FloatAsInt(bl!(Characteristic_Float, a(1), a(2))) as isize,
        BOTLIB_AI_CHARACTERISTIC_BFLOAT => {
            FloatAsInt(bl!(Characteristic_BFloat, a(1), a(2), vmf_(3), vmf_(4))) as isize
        }
        BOTLIB_AI_CHARACTERISTIC_INTEGER => bl!(Characteristic_Integer, a(1), a(2)) as isize,
        BOTLIB_AI_CHARACTERISTIC_BINTEGER => bl!(Characteristic_BInteger, a(1), a(2), a(3), a(4)) as isize,
        BOTLIB_AI_CHARACTERISTIC_STRING => {
            bl!(Characteristic_String, a(1), a(2), (vbuf(3), cnt(3, 4, 1)));
            0
        }

        BOTLIB_AI_ALLOC_CHAT_STATE => bl!(BotAllocChatState) as isize,
        BOTLIB_AI_FREE_CHAT_STATE => {
            bl!(BotFreeChatState, a(1));
            0
        }
        BOTLIB_AI_QUEUE_CONSOLE_MESSAGE => {
            bl!(BotQueueConsoleMessage, a(1), a(2), vms(3)?);
            0
        }
        BOTLIB_AI_REMOVE_CONSOLE_MESSAGE => {
            bl!(BotRemoveConsoleMessage, a(1), a(2));
            0
        }
        BOTLIB_AI_NEXT_CONSOLE_MESSAGE => bl!(BotNextConsoleMessage, a(1), out(2, BOT_CONSOLEMESSAGE)?) as isize,
        BOTLIB_AI_NUM_CONSOLE_MESSAGE => bl!(BotNumConsoleMessages, a(1)) as isize,
        BOTLIB_AI_INITIAL_CHAT => {
            bl!(
                BotInitialChat,
                a(1),
                vms(2)?,
                a(3),
                vms(4)?,
                vms(5)?,
                vms(6)?,
                vms(7)?,
                vms(8)?,
                vms(9)?,
                vms(10)?,
                vms(11)?
            );
            0
        }
        BOTLIB_AI_NUM_INITIAL_CHATS => bl!(BotNumInitialChats, a(1), vms(2)?) as isize,
        BOTLIB_AI_REPLY_CHAT => bl!(
            BotReplyChat,
            a(1),
            vms(2)?,
            a(3),
            a(4),
            vms(5)?,
            vms(6)?,
            vms(7)?,
            vms(8)?,
            vms(9)?,
            vms(10)?,
            vms(11)?,
            vms(12)?
        ) as isize,
        BOTLIB_AI_CHAT_LENGTH => bl!(BotChatLength, a(1)) as isize,
        BOTLIB_AI_ENTER_CHAT => {
            bl!(BotEnterChat, a(1), a(2), a(3));
            0
        }
        BOTLIB_AI_GET_CHAT_MESSAGE => {
            bl!(BotGetChatMessage, a(1), (vbuf(2), cnt(2, 3, 1)));
            0
        }
        BOTLIB_AI_STRING_CONTAINS => bl!(StringContains, vms(1)?, vms(2)?, a(3)) as isize,
        BOTLIB_AI_FIND_MATCH => bl!(BotFindMatch, vms(1)?, out(2, BOT_MATCH)?, a(3)) as isize,
        BOTLIB_AI_MATCH_VARIABLE => {
            bl!(BotMatchVariable, vm.arg_ptr::<bot_match_t>(args, 1)?, a(2), (vbuf(3), cnt(3, 4, 1)));
            0
        }
        BOTLIB_AI_UNIFY_WHITE_SPACES => {
            let string = vms(1)?;
            if string.is_null() {
                return null_arg();
            }
            // in place: it only shortens the string
            let len = strlen(string) + 1;
            botlib().UnifyWhiteSpaces(std::slice::from_raw_parts_mut(string, len));
            0
        }
        BOTLIB_AI_REPLACE_SYNONYMS => {
            replace_synonyms(vm, args)?;
            0
        }
        BOTLIB_AI_LOAD_CHAT_FILE => bl!(BotLoadChatFile, a(1), vms(2)?, vms(3)?) as isize,
        BOTLIB_AI_SET_CHAT_GENDER => {
            bl!(BotSetChatGender, a(1), a(2));
            0
        }
        BOTLIB_AI_SET_CHAT_NAME => {
            bl!(BotSetChatName, a(1), vms(2)?, a(3));
            0
        }

        BOTLIB_AI_RESET_GOAL_STATE => {
            bl!(BotResetGoalState, a(1));
            0
        }
        BOTLIB_AI_RESET_AVOID_GOALS => {
            bl!(BotResetAvoidGoals, a(1));
            0
        }
        BOTLIB_AI_REMOVE_FROM_AVOID_GOALS => {
            bl!(BotRemoveFromAvoidGoals, a(1), a(2));
            0
        }
        BOTLIB_AI_PUSH_GOAL => {
            bl!(BotPushGoal, a(1), goal(2)?);
            0
        }
        BOTLIB_AI_POP_GOAL => {
            bl!(BotPopGoal, a(1));
            0
        }
        BOTLIB_AI_EMPTY_GOAL_STACK => {
            bl!(BotEmptyGoalStack, a(1));
            0
        }
        BOTLIB_AI_DUMP_AVOID_GOALS => {
            bl!(BotDumpAvoidGoals, a(1));
            0
        }
        BOTLIB_AI_DUMP_GOAL_STACK => {
            bl!(BotDumpGoalStack, a(1));
            0
        }
        BOTLIB_AI_GOAL_NAME => {
            bl!(BotGoalName, a(1), (vbuf(2), cnt(2, 3, 1)));
            0
        }
        BOTLIB_AI_GET_TOP_GOAL => bl!(BotGetTopGoal, a(1), out(2, BOT_GOAL)?) as isize,
        BOTLIB_AI_GET_SECOND_GOAL => bl!(BotGetSecondGoal, a(1), out(2, BOT_GOAL)?) as isize,
        BOTLIB_AI_CHOOSE_LTG_ITEM => bl!(BotChooseLTGItem, a(1), v3(2)?, inventory(3)?, a(4)) as isize,
        BOTLIB_AI_CHOOSE_NBG_ITEM => {
            bl!(BotChooseNBGItem, a(1), v3(2)?, inventory(3)?, a(4), goal(5)?, vmf_(6)) as isize
        }
        BOTLIB_AI_TOUCHING_GOAL => bl!(BotTouchingGoal, v3(1)?, goal(2)?) as isize,
        BOTLIB_AI_ITEM_GOAL_IN_VIS_BUT_NOT_VISIBLE => {
            bl!(BotItemGoalInVisButNotVisible, a(1), v3(2)?, v3(3)?, goal(4)?) as isize
        }
        BOTLIB_AI_GET_LEVEL_ITEM_GOAL => bl!(BotGetLevelItemGoal, a(1), vms(2)?, out(3, BOT_GOAL)?) as isize,
        BOTLIB_AI_GET_NEXT_CAMP_SPOT_GOAL => bl!(BotGetNextCampSpotGoal, a(1), out(2, BOT_GOAL)?) as isize,
        BOTLIB_AI_GET_MAP_LOCATION_GOAL => bl!(BotGetMapLocationGoal, vms(1)?, out(2, BOT_GOAL)?) as isize,
        BOTLIB_AI_AVOID_GOAL_TIME => FloatAsInt(bl!(BotAvoidGoalTime, a(1), a(2))) as isize,
        BOTLIB_AI_SET_AVOID_GOAL_TIME => {
            bl!(BotSetAvoidGoalTime, a(1), a(2), vmf_(3));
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
        BOTLIB_AI_LOAD_ITEM_WEIGHTS => bl!(BotLoadItemWeights, a(1), vms(2)?) as isize,
        BOTLIB_AI_FREE_ITEM_WEIGHTS => {
            bl!(BotFreeItemWeights, a(1));
            0
        }
        BOTLIB_AI_INTERBREED_GOAL_FUZZY_LOGIC => {
            bl!(BotInterbreedGoalFuzzyLogic, a(1), a(2), a(3));
            0
        }
        BOTLIB_AI_SAVE_GOAL_FUZZY_LOGIC => {
            bl!(BotSaveGoalFuzzyLogic, a(1), vms(2)?);
            0
        }
        BOTLIB_AI_MUTATE_GOAL_FUZZY_LOGIC => {
            bl!(BotMutateGoalFuzzyLogic, a(1), vmf_(2));
            0
        }
        BOTLIB_AI_ALLOC_GOAL_STATE => bl!(BotAllocGoalState, a(1)) as isize,
        BOTLIB_AI_FREE_GOAL_STATE => {
            bl!(BotFreeGoalState, a(1));
            0
        }

        BOTLIB_AI_RESET_MOVE_STATE => {
            bl!(BotResetMoveState, a(1));
            0
        }
        BOTLIB_AI_ADD_AVOID_SPOT => {
            bl!(BotAddAvoidSpot, a(1), v3(2)?, vmf_(3), a(4));
            0
        }
        BOTLIB_AI_MOVE_TO_GOAL => {
            bl!(BotMoveToGoal, out(1, BOT_MOVERESULT)?, a(2), goal(3)?, a(4));
            0
        }
        BOTLIB_AI_MOVE_IN_DIRECTION => bl!(BotMoveInDirection, a(1), v3(2)?, vmf_(3), a(4)) as isize,
        BOTLIB_AI_RESET_AVOID_REACH => {
            bl!(BotResetAvoidReach, a(1));
            0
        }
        BOTLIB_AI_RESET_LAST_AVOID_REACH => {
            bl!(BotResetLastAvoidReach, a(1));
            0
        }
        BOTLIB_AI_REACHABILITY_AREA => bl!(BotReachabilityArea, v3(1)?, a(2)) as isize,
        BOTLIB_AI_MOVEMENT_VIEW_TARGET => {
            bl!(BotMovementViewTarget, a(1), goal(2)?, a(3), vmf_(4), out(5, VEC3)?) as isize
        }
        BOTLIB_AI_PREDICT_VISIBLE_POSITION => {
            bl!(BotPredictVisiblePosition, v3(1)?, a(2), goal(3)?, a(4), out(5, VEC3)?) as isize
        }
        BOTLIB_AI_ALLOC_MOVE_STATE => bl!(BotAllocMoveState) as isize,
        BOTLIB_AI_FREE_MOVE_STATE => {
            bl!(BotFreeMoveState, a(1));
            0
        }
        BOTLIB_AI_INIT_MOVE_STATE => {
            bl!(BotInitMoveState, a(1), vm.arg_ptr::<bot_initmove_t>(args, 2)?);
            0
        }

        BOTLIB_AI_CHOOSE_BEST_FIGHT_WEAPON => bl!(BotChooseBestFightWeapon, a(1), inventory(2)?) as isize,
        BOTLIB_AI_GET_WEAPON_INFO => {
            bl!(BotGetWeaponInfo, a(1), a(2), out(3, WEAPONINFO)?);
            0
        }
        BOTLIB_AI_LOAD_WEAPON_WEIGHTS => bl!(BotLoadWeaponWeights, a(1), vms(2)?) as isize,
        BOTLIB_AI_ALLOC_WEAPON_STATE => bl!(BotAllocWeaponState) as isize,
        BOTLIB_AI_FREE_WEAPON_STATE => {
            bl!(BotFreeWeaponState, a(1));
            0
        }
        BOTLIB_AI_RESET_WEAPON_STATE => {
            bl!(BotResetWeaponState, a(1));
            0
        }

        BOTLIB_AI_GENETIC_PARENTS_AND_CHILD_SELECTION => {
            // the ranks are read only for up to 256 bots
            let ranks = out(2, len(1).min(256) * INT)?;
            bl!(GeneticParentsAndChildSelection, (ranks, len(1).min(256) as c_int), out(3, INT)?, out(4, INT)?, out(5, INT)?) as isize
        }

        TRAP_MEMSET => {
            if a(3) >= 0 {
                memset(out(1, len(3))?, a(2) as c_int, len(3));
            }
            0
        }

        TRAP_MEMCPY => {
            if a(3) >= 0 {
                memcpy(out(1, len(3))?, out(2, len(3))?, len(3));
            }
            0
        }

        TRAP_STRNCPY => {
            if a(3) >= 0 {
                strncpy(out(1, len(3))? as *mut c_char, vm.arg_string(args, 2, len(3))?, len(3));
            }
            a(1)
        }

        TRAP_SIN => FloatAsInt((vmf_(1) as f64).sin() as f32) as isize,

        TRAP_COS => FloatAsInt((vmf_(1) as f64).cos() as f32) as isize,

        TRAP_ATAN2 => FloatAsInt((vmf_(1) as f64).atan2(vmf_(2) as f64) as f32) as isize,

        TRAP_SQRT => FloatAsInt((vmf_(1) as f64).sqrt() as f32) as isize,

        TRAP_MATRIXMULTIPLY => {
            MatrixMultiply(
                vm.arg_ptr::<[vec3_t; 3]>(args, 1)? as _,
                vm.arg_ptr::<[vec3_t; 3]>(args, 2)? as _,
                out(3, 3 * VEC3)? as _,
            );
            0
        }

        TRAP_ANGLEVECTORS => {
            AngleVectors(v3(1)? as _, out(2, VEC3)? as _, out(3, VEC3)? as _, out(4, VEC3)? as _);
            0
        }

        TRAP_PERPENDICULARVECTOR => {
            PerpendicularVector(out(1, VEC3)? as _, v3(2)? as _);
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
pub unsafe fn SV_ShutdownGameProgs() -> ComResult<()> {
    let gvm = state().gvm;
    if gvm.is_null() {
        return Ok(());
    }
    game_shutdown(gvm, false)?;
    vm_free(gvm);
    state().gvm = null_mut();
    Ok(())
}

/// Called for both a full init and a restart
pub(crate) unsafe fn SV_InitGameVM(restart: c_int) -> ComResult<()> {
    let st = state();
    // start the entity parsing at the beginning
    st.sv.entityParsePoint = CM_EntityString();

    // clear all gentity pointers that might still be set from
    // a previous level
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=522
    //   now done before GAME_INIT call
    for cl in st.svs.clients.iter_mut().take(sv_maxclients.get().integer().max(0) as usize) {
        cl.gentity = null_mut();
    }

    // use the current msec count for a random seed
    // init for this gamestate
    let (gvm, time) = (st.gvm, st.svs.time);
    game_init(gvm, time, Com_Milliseconds(), restart != 0)?;
    Ok(())
}

/// Called on a map_restart, but not on a normal map change
pub(crate) unsafe fn SV_RestartGameProgs() -> ComResult<()> {
    let gvm = state().gvm;
    if gvm.is_null() {
        return Ok(());
    }
    game_shutdown(gvm, true)?;

    // do a restart instead of a free
    let gvm = vm_restart(state().gvm)?;
    state().gvm = gvm;
    if gvm.is_null() {
        // bk001212 - as done below
        return com_err!(ERR_FATAL as c_int, c!("VM_Restart on game failed"));
    }

    SV_InitGameVM(1)?;
    Ok(())
}

/// Called on a normal map change, not on a map_restart
pub(crate) unsafe fn SV_InitGameProgs() -> ComResult<()> {
    //FIXME these are temp while I make bots run in vm
    let var = Cvar_Get(c!("bot_enable"), c!("1"), CVAR_LATCH)?;
    BOT.get().bot_enable = if !var.is_null() { (*var).integer } else { 0 };

    // load the dll or bytecode
    let gvm = vm_create(
        c!("qagame"),
        SV_GameSystemCalls,
        ModuleImports::Game(&crate::game_imports::GAME_IMPORTS),
        c_ftoi(Cvar_VariableValue(c!("vm_game"))) as vmInterpret_t,
    )?;
    state().gvm = gvm;
    if gvm.is_null() {
        return com_err!(ERR_FATAL as c_int, c!("VM_Create on game failed"));
    }

    SV_InitGameVM(0)?;
    Ok(())
}

/// See if the current console command is claimed by the game
pub unsafe fn SV_GameCommand() -> ComResult<qboolean> {
    let st = state();
    if st.sv.state != SvState::Game {
        return Ok(qfalse);
    }

    let gvm = st.gvm;
    Ok(game_console_command(gvm)? as qboolean)
}

// ---- the server's calls into the game: the native module's GameExports,
// or the QVM's vmMain ----

/// `native` for a native game module (inside vm_call_native), `qvm`
/// (vm_call) for a QVM
unsafe fn game<R>(
    gvm: *mut Vm,
    native: impl FnOnce(&dyn GameExports) -> R,
    qvm: impl FnOnce() -> ComResult<R>,
) -> ComResult<R> {
    match game_exports(gvm) {
        Some(g) => vm_call_native(gvm, || native(g)),
        None => qvm(),
    }
}

/// GAME_INIT
pub(crate) unsafe fn game_init(gvm: *mut Vm, levelTime: c_int, randomSeed: c_int, restart: bool) -> ComResult<()> {
    game(
        gvm,
        |g| g.Init(levelTime, randomSeed, restart),
        || vm_call(gvm, GAME_INIT as c_int, &[levelTime, randomSeed, restart as c_int]).map(drop),
    )
}

/// GAME_SHUTDOWN
pub(crate) unsafe fn game_shutdown(gvm: *mut Vm, restart: bool) -> ComResult<()> {
    game(gvm, |g| g.Shutdown(restart), || vm_call(gvm, GAME_SHUTDOWN as c_int, &[restart as c_int]).map(drop))
}

/// GAME_CLIENT_CONNECT: None, or why the game refuses the client
pub(crate) unsafe fn game_client_connect(
    gvm: *mut Vm,
    clientNum: c_int,
    firstTime: bool,
    isBot: bool,
) -> ComResult<Option<std::ffi::CString>> {
    game(
        gvm,
        |g| g.ClientConnect(clientNum, firstTime, isBot),
        || {
            let r = vm_call(gvm, GAME_CLIENT_CONNECT as c_int, &[clientNum, firstTime as c_int, isBot as c_int])?;
            // copied out: the pointer is only valid inside the call
            let p = (*gvm).explicit_arg_string(r)?;
            Ok((!p.is_null()).then(|| std::ffi::CStr::from_ptr(p).to_owned()))
        },
    )
}

/// GAME_CLIENT_BEGIN
pub(crate) unsafe fn game_client_begin(gvm: *mut Vm, clientNum: c_int) -> ComResult<()> {
    game(gvm, |g| g.ClientBegin(clientNum), || vm_call(gvm, GAME_CLIENT_BEGIN as c_int, &[clientNum]).map(drop))
}

/// GAME_CLIENT_USERINFO_CHANGED
pub(crate) unsafe fn game_client_userinfo_changed(gvm: *mut Vm, clientNum: c_int) -> ComResult<()> {
    game(
        gvm,
        |g| g.ClientUserinfoChanged(clientNum),
        || vm_call(gvm, GAME_CLIENT_USERINFO_CHANGED as c_int, &[clientNum]).map(drop),
    )
}

/// GAME_CLIENT_DISCONNECT
pub(crate) unsafe fn game_client_disconnect(gvm: *mut Vm, clientNum: c_int) -> ComResult<()> {
    game(
        gvm,
        |g| g.ClientDisconnect(clientNum),
        || vm_call(gvm, GAME_CLIENT_DISCONNECT as c_int, &[clientNum]).map(drop),
    )
}

/// GAME_CLIENT_COMMAND
pub(crate) unsafe fn game_client_command(gvm: *mut Vm, clientNum: c_int) -> ComResult<()> {
    game(gvm, |g| g.ClientCommand(clientNum), || vm_call(gvm, GAME_CLIENT_COMMAND as c_int, &[clientNum]).map(drop))
}

/// GAME_CLIENT_THINK
pub(crate) unsafe fn game_client_think(gvm: *mut Vm, clientNum: c_int) -> ComResult<()> {
    game(gvm, |g| g.ClientThink(clientNum), || vm_call(gvm, GAME_CLIENT_THINK as c_int, &[clientNum]).map(drop))
}

/// GAME_RUN_FRAME
pub(crate) unsafe fn game_run_frame(gvm: *mut Vm, levelTime: c_int) -> ComResult<()> {
    game(gvm, |g| g.RunFrame(levelTime), || vm_call(gvm, GAME_RUN_FRAME as c_int, &[levelTime]).map(drop))
}

/// GAME_CONSOLE_COMMAND: whether the game took the command
pub(crate) unsafe fn game_console_command(gvm: *mut Vm) -> ComResult<bool> {
    game(gvm, |g| g.ConsoleCommand(), || Ok(vm_call(gvm, GAME_CONSOLE_COMMAND as c_int, &[])? as qboolean != 0))
}

/// BOTAI_START_FRAME
pub(crate) unsafe fn game_bot_ai_start_frame(gvm: *mut Vm, time: c_int) -> ComResult<()> {
    game(gvm, |g| _ = g.BotAIStartFrame(time), || vm_call(gvm, BOTAI_START_FRAME as c_int, &[time]).map(drop))
}
