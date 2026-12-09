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
//!   (qcommon's VM_ArgBlock, VM_ArgString, VM_ArgCount): a block
//!   (TRAP_MEMSET/MEMCPY/STRNCPY as ioq3, G_FS_READ/WRITE, every struct or
//!   vector the engine or the botlib writes, G_LOCATE_GAME_DATA's arrays)
//!   or a C string that crosses it is ERR_DROP; a (buffer, size) output
//!   (G_ARGV, the cvar, configstring, userinfo, serverinfo, entity token
//!   and botlib string buffers, G_ENTITIES_IN_BOX's list ...) is cut to
//!   what fits. Fixed-size inputs the engine only reads (vectors, entities,
//!   goals) are masked as before. A native module's pointers are unchecked.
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

use std::ffi::{c_char, c_int, c_void};
use std::mem::size_of;
use std::ptr::null_mut;

use q3shared::c;
use q3shared::c_ftoi;
use q3shared::libc::{atoi, memcpy, memset, strlen, strncpy};
use q3shared::q_math::{vec3_origin, AngleVectors, MatrixMultiply, PerpendicularVector};
use q3shared::q_shared::{Q_strncpyz, COM_Parse};
use qcommon::cm::load::{cm, CM_EntityString, CM_InlineModel, CM_ModelBounds};
use qcommon::cm::load::{CM_LeafArea, CM_LeafCluster};
use qcommon::cm::test::{CM_AdjustAreaPortalState, CM_AreasConnected, CM_ClusterPVS, CM_PointLeafnum};
use qcommon::cm::trace::CM_TransformedBoxTrace;
use qcommon::cmd::{Cbuf_ExecuteText, Cmd_Argc, Cmd_ArgvBuffer};
use qcommon::common::{Com_Error, Com_Milliseconds, Com_Printf, Com_RealTime};
use qcommon::cvar::{Cvar_Get, Cvar_InfoString, Cvar_Register, Cvar_Set, Cvar_Update, Cvar_VariableIntegerValue, Cvar_VariableStringBuffer, Cvar_VariableValue};
use qcommon::files::{FS_FCloseFile, FS_FOpenFileByMode, FS_GetFileList, FS_Read2, FS_Seek, FS_Write};
use qcommon::vm::{
    VM_ArgBlock, VM_ArgCount, VM_ArgPtr, VM_ArgRoom, VM_ArgString, VM_Call, VM_Create, VM_Free, VM_Restart,
};

use crate::engine::{Sys_Milliseconds, Sys_SnapVector};
use crate::sv_bot::{
    bot_enable, BotImport_DebugPolygonCreate, BotImport_DebugPolygonDelete, SV_BotAllocateClient, SV_BotFreeClient,
    SV_BotGetConsoleMessage, SV_BotGetSnapshotEntity, SV_BotLibSetup, SV_BotLibShutdown,
};
use crate::sv_client::{SV_ClientThink, SV_DropClient};
use crate::sv_init::{SV_GetConfigstring, SV_GetUserinfo, SV_SetConfigstring, SV_SetUserinfo};
use crate::sv_main::{gvm, sv, sv_maxclients, svs};
use crate::sv_world::{SV_AreaEntities, SV_ClipHandleForEntity, SV_LinkEntity, SV_PointContents, SV_Trace, SV_UnlinkEntity};
use q3types::*;

#[no_mangle]
pub static mut botlib_export: *mut botlib_export_t = null_mut();

// these functions must be used instead of pointer arithmetic, because
// the game allocates gentities with private information after the server shared part
pub(crate) unsafe fn SV_GentityNum(num: c_int) -> *mut sharedEntity_t {
    (sv.gentities as *mut u8).wrapping_offset(sv.gentitySize.wrapping_mul(num) as isize) as *mut sharedEntity_t
}

pub(crate) unsafe fn SV_GameClientNum(num: c_int) -> *mut playerState_t {
    (sv.gameClients as *mut u8).wrapping_offset(sv.gameClientSize.wrapping_mul(num) as isize) as *mut playerState_t
}

pub(crate) unsafe fn SV_SvEntityForGentity(gEnt: *mut sharedEntity_t) -> *mut svEntity_t {
    if gEnt.is_null() || (*gEnt).s.number < 0 || (*gEnt).s.number >= MAX_GENTITIES {
        Com_Error(ERR_DROP as c_int, c!("SV_SvEntityForGentity: bad gEnt"));
    }
    &mut sv.svEntities[(*gEnt).s.number as usize]
}

pub(crate) unsafe fn SV_GEntityForSvEntity(svEnt: *mut svEntity_t) -> *mut sharedEntity_t {
    let num = svEnt.offset_from(sv.svEntities.as_ptr()) as c_int;
    SV_GentityNum(num)
}

/// Sends a command string to a client
pub(crate) unsafe fn SV_GameSendServerCommand(clientNum: c_int, text: *const c_char) {
    if clientNum == -1 {
        SV_SendServerCommand!(null_mut(), c!("%s"), text);
    } else {
        if clientNum < 0 || clientNum >= (*sv_maxclients).integer {
            return;
        }
        SV_SendServerCommand!(svs.clients.offset(clientNum as isize), c!("%s"), text);
    }
}

/// Disconnects the client with a message
pub(crate) unsafe fn SV_GameDropClient(clientNum: c_int, reason: *const c_char) {
    if clientNum < 0 || clientNum >= (*sv_maxclients).integer {
        return;
    }
    SV_DropClient(svs.clients.offset(clientNum as isize), reason);
}

/// sets mins and maxs for inline bmodels
pub(crate) unsafe fn SV_SetBrushModel(ent: *mut sharedEntity_t, name: *const c_char) {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];

    if name.is_null() {
        Com_Error(ERR_DROP as c_int, c!("SV_SetBrushModel: NULL"));
    }

    if *name != b'*' as c_char {
        Com_Error(ERR_DROP as c_int, c!("SV_SetBrushModel: %s isn't a brush model"), name);
    }

    (*ent).s.modelindex = atoi(name.add(1));

    let h = CM_InlineModel((*ent).s.modelindex);
    CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr());
    (*ent).r.mins = mins;
    (*ent).r.maxs = maxs;
    (*ent).r.bmodel = 1;

    (*ent).r.contents = -1; // we don't know exactly what is in the brushes

    SV_LinkEntity(ent); // FIXME: remove
}

/// `mask[cluster >> 3] & (1 << (cluster & 7))`, with `mask[-1]` read only
/// where it is inside cm.visibility (see the module doc).
unsafe fn pvs_bit(mask: *const byte, cluster: c_int) -> bool {
    let index = (cluster >> 3) as isize;
    if index < 0 && (mask as usize) < (cm.visibility as usize).wrapping_add((-index) as usize) {
        return false;
    }
    (*mask.offset(index) as c_int) & (1 << (cluster & 7)) != 0
}

/// Also checks portalareas so that doors block sight
pub(crate) unsafe fn SV_inPVS(p1: *const f32, p2: *const f32) -> c_int {
    let mut leafnum = CM_PointLeafnum(p1);
    let mut cluster = CM_LeafCluster(leafnum);
    let area1 = CM_LeafArea(leafnum);
    let mask = CM_ClusterPVS(cluster);

    leafnum = CM_PointLeafnum(p2);
    cluster = CM_LeafCluster(leafnum);
    let area2 = CM_LeafArea(leafnum);
    if !mask.is_null() && !pvs_bit(mask, cluster) {
        return 0;
    }
    if CM_AreasConnected(area1, area2) == 0 {
        return 0; // a door blocks sight
    }
    1
}

/// Does NOT check portalareas
pub(crate) unsafe fn SV_inPVSIgnorePortals(p1: *const f32, p2: *const f32) -> c_int {
    let mut leafnum = CM_PointLeafnum(p1);
    let mut cluster = CM_LeafCluster(leafnum);
    let _area1 = CM_LeafArea(leafnum);
    let mask = CM_ClusterPVS(cluster);

    leafnum = CM_PointLeafnum(p2);
    cluster = CM_LeafCluster(leafnum);
    let _area2 = CM_LeafArea(leafnum);

    if !mask.is_null() && !pvs_bit(mask, cluster) {
        return 0;
    }

    1
}

pub(crate) unsafe fn SV_AdjustAreaPortalState(ent: *mut sharedEntity_t, open: c_int) {
    let svEnt = SV_SvEntityForGentity(ent);
    if (*svEnt).areanum2 == -1 {
        return;
    }
    CM_AdjustAreaPortalState((*svEnt).areanum, (*svEnt).areanum2, open);
}

pub(crate) unsafe fn SV_EntityContact(mins: *mut f32, maxs: *mut f32, gEnt: *const sharedEntity_t, capsule: c_int) -> c_int {
    let mut trace: trace_t = std::mem::zeroed();

    // check for exact collision
    let origin = (*gEnt).r.currentOrigin.as_ptr();
    let angles = (*gEnt).r.currentAngles.as_ptr();

    let ch = SV_ClipHandleForEntity(gEnt);
    CM_TransformedBoxTrace(&mut trace, vec3_origin.as_ptr(), vec3_origin.as_ptr(), mins, maxs, ch, -1, origin, angles, capsule);

    trace.startsolid as c_int
}

pub(crate) unsafe fn SV_GetServerinfo(buffer: *mut c_char, bufferSize: c_int) {
    if bufferSize < 1 {
        Com_Error(ERR_DROP as c_int, c!("SV_GetServerinfo: bufferSize == %i"), bufferSize);
    }
    Q_strncpyz(buffer, Cvar_InfoString(CVAR_SERVERINFO), bufferSize);
}

pub unsafe fn SV_LocateGameData(
    gEnts: *mut sharedEntity_t,
    numGEntities: c_int,
    sizeofGEntity_t: c_int,
    clients: *mut playerState_t,
    sizeofGameClient: c_int,
) {
    sv.gentities = gEnts;
    sv.gentitySize = sizeofGEntity_t;
    sv.num_entities = numGEntities;

    sv.gameClients = clients;
    sv.gameClientSize = sizeofGameClient;
}

pub(crate) unsafe fn SV_GetUsercmd(clientNum: c_int, cmd: *mut usercmd_t) {
    if clientNum < 0 || clientNum >= (*sv_maxclients).integer {
        Com_Error(ERR_DROP as c_int, c!("SV_GetUsercmd: bad clientNum:%i"), clientNum);
    }
    *cmd = (*svs.clients.offset(clientNum as isize)).lastUsercmd;
}

//==============================================

pub fn FloatAsInt(f: f32) -> c_int {
    f.to_bits() as c_int
}

/// VMF: a float passed in the low 32 bits of the argument.
#[inline]
fn vmf(x: isize) -> f32 {
    f32::from_bits(x as c_int as u32)
}

/// Calls a botlib export through its function pointer, converting each
/// argument as C's implicit conversions to the prototype would.
macro_rules! bl {
    ($f:expr $(, $a:expr)* $(,)?) => {
        ($f.unwrap())($($a as _),*)
    };
}

/// The bytes the botlib writes through its struct pointers into the
/// game's memory: the structs' sizes (be_aas.h, be_ai_*.h).
mod botlib_sizes {
    use std::mem::{offset_of, size_of};
    use q3types::*;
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
/// A native module gets the call as it was.
unsafe fn pc_source_file_and_line(args: *mut isize) -> isize {
    let f = (*botlib_export).PC_SourceFileAndLine.unwrap();
    if VM_ArgRoom(args, 2).is_none() {
        return f(*args.add(1) as c_int, VM_ArgPtr(*args.add(2)) as _, VM_ArgPtr(*args.add(3)) as _) as isize;
    }
    let mut name = [0 as c_char; 1024];
    let mut line: c_int = 0;
    let r = f(*args.add(1) as c_int, name.as_mut_ptr(), &mut line);
    if r != 0 {
        let n = strlen(name.as_ptr()) + 1;
        memcpy(VM_ArgBlock(args, 2, n), name.as_ptr() as *const c_void, n);
        *(VM_ArgBlock(args, 3, size_of::<c_int>()) as *mut c_int) = line;
    }
    r as isize
}

/// BotReplaceSynonyms lengthens the string in place, up to MAX_MESSAGE_SIZE
/// bytes with its terminator. For a bytecode module with less than that
/// left before its segment's end, it works in a buffer of that size, and
/// what fits is copied back, cut and terminated at the end.
unsafe fn replace_synonyms(args: *mut isize) {
    let f = (*botlib_export).ai.BotReplaceSynonyms.unwrap();
    let s = VM_ArgString(args, 1, usize::MAX);
    match VM_ArgRoom(args, 1) {
        Some(room) if room < botlib_sizes::MESSAGE => {
            let mut buf = [0 as c_char; botlib_sizes::MESSAGE];
            memcpy(buf.as_mut_ptr() as *mut c_void, s as *const c_void, strlen(s) + 1);
            f(buf.as_mut_ptr(), *args.add(2) as _);
            let n = (strlen(buf.as_ptr()) + 1).min(room);
            memcpy(s as *mut c_void, buf.as_ptr() as *const c_void, n);
            *s.add(n - 1) = 0;
        }
        _ => f(s, *args.add(2) as _),
    }
}

/// The module is making a system call.
///
/// Pointer arguments: `vma` for what the engine reads a fixed size of,
/// `vms` for a C string it reads (its NUL must come before the segment's
/// end), `out(i, len)` for `len` bytes it writes (or reads, with an
/// explicit length): past the end of a bytecode module's data segment
/// these are ERR_DROP. `cnt(i, k, size)` is the count args[k] of `size`
/// byte elements of the output buffer args[i], cut to what fits.
pub unsafe extern "C" fn SV_GameSystemCalls(args: *mut isize) -> isize {
    use botlib_sizes::*;
    let a = |i: usize| *args.add(i);
    let vma = |i: usize| VM_ArgPtr(*args.add(i));
    let vms = |i: usize| VM_ArgString(args, i, usize::MAX);
    let out = |i: usize, len: usize| VM_ArgBlock(args, i, len);
    let cnt = |i: usize, k: usize, size: usize| VM_ArgCount(args, i, *args.add(k) as c_int, size);
    // a length argument, as the bytes it covers (none if negative)
    let len = |k: usize| (*args.add(k) as c_int).max(0) as usize;
    let vmf_ = |i: usize| vmf(*args.add(i));
    let be = || &*botlib_export;
    const VEC3: usize = size_of::<vec3_t>();
    const INT: usize = size_of::<c_int>();

    // the C switches on the whole intptr_t: a number outside the enums'
    // 32-bit range matches no case
    let n = a(0);
    let callnum = if n as u32 as isize == n { n as u32 } else { u32::MAX };
    match callnum {
        G_PRINT => {
            Com_Printf(c!("%s"), vms(1));
            0
        }
        G_ERROR => {
            Com_Error(ERR_DROP as c_int, c!("%s"), vms(1));
        }
        G_MILLISECONDS => Sys_Milliseconds() as isize,
        G_CVAR_REGISTER => {
            Cvar_Register(out(1, size_of::<vmCvar_t>()) as _, vms(2), vms(3), a(4) as c_int);
            0
        }
        G_CVAR_UPDATE => {
            Cvar_Update(out(1, size_of::<vmCvar_t>()) as _);
            0
        }
        G_CVAR_SET => {
            Cvar_Set(vms(1), vms(2));
            0
        }
        G_CVAR_VARIABLE_INTEGER_VALUE => Cvar_VariableIntegerValue(vms(1)) as isize,
        G_CVAR_VARIABLE_STRING_BUFFER => {
            Cvar_VariableStringBuffer(vms(1), vma(2) as _, cnt(2, 3, 1));
            0
        }
        G_ARGC => Cmd_Argc() as isize,
        G_ARGV => {
            Cmd_ArgvBuffer(a(1) as c_int, vma(2) as _, cnt(2, 3, 1));
            0
        }
        G_SEND_CONSOLE_COMMAND => {
            Cbuf_ExecuteText(a(1) as c_int, vms(2));
            0
        }

        G_FS_FOPEN_FILE => FS_FOpenFileByMode(vms(1), out(2, INT) as _, a(3) as _) as isize,
        G_FS_READ => {
            FS_Read2(out(1, len(2)), a(2) as c_int, a(3) as _);
            0
        }
        G_FS_WRITE => {
            FS_Write(out(1, len(2)), a(2) as c_int, a(3) as _);
            0
        }
        G_FS_FCLOSE_FILE => {
            FS_FCloseFile(a(1) as _);
            0
        }
        G_FS_GETFILELIST => FS_GetFileList(vms(1), vms(2), vma(3) as _, cnt(3, 4, 1)) as isize,
        G_FS_SEEK => FS_Seek(a(1) as _, a(2) as _, a(3) as c_int) as isize,

        G_LOCATE_GAME_DATA => {
            // the server reaches entities up to numGEntities, and any
            // number below MAX_GENTITIES the game names (a trace's pass
            // entity, a client's), and game clients up to sv_maxclients,
            // each through the module's struct size (the game's arrays are
            // MAX_GENTITIES and MAX_CLIENTS long)
            let maxclients = (*sv_maxclients).integer;
            let array = |num: c_int, stride: c_int, elem: usize| match num {
                ..=0 => 0,
                _ if (stride as usize) < elem || stride < 0 => usize::MAX,
                _ => (num as usize - 1) * stride as usize + elem,
            };
            let gents = out(1, array((a(2) as c_int).max(MAX_GENTITIES), a(3) as c_int, size_of::<sharedEntity_t>()));
            let clients = out(4, array(maxclients, a(5) as c_int, size_of::<playerState_t>()));
            SV_LocateGameData(gents as _, a(2) as c_int, a(3) as c_int, clients as _, a(5) as c_int);
            0
        }
        G_DROP_CLIENT => {
            SV_GameDropClient(a(1) as c_int, vms(2));
            0
        }
        G_SEND_SERVER_COMMAND => {
            SV_GameSendServerCommand(a(1) as c_int, vms(2));
            0
        }
        G_LINKENTITY => {
            SV_LinkEntity(out(1, size_of::<sharedEntity_t>()) as _);
            0
        }
        G_UNLINKENTITY => {
            SV_UnlinkEntity(out(1, size_of::<sharedEntity_t>()) as _);
            0
        }
        G_ENTITIES_IN_BOX => SV_AreaEntities(vma(1) as _, vma(2) as _, vma(3) as _, cnt(3, 4, INT)) as isize,
        G_ENTITY_CONTACT => SV_EntityContact(vma(1) as _, vma(2) as _, vma(3) as _, /*int capsule*/ 0) as isize,
        G_ENTITY_CONTACTCAPSULE => SV_EntityContact(vma(1) as _, vma(2) as _, vma(3) as _, /*int capsule*/ 1) as isize,
        G_TRACE => {
            let results = out(1, size_of::<trace_t>());
            SV_Trace(results as _, vma(2) as _, vma(3) as _, vma(4) as _, vma(5) as _, a(6) as c_int, a(7) as c_int, /*int capsule*/ 0);
            0
        }
        G_TRACECAPSULE => {
            let results = out(1, size_of::<trace_t>());
            SV_Trace(results as _, vma(2) as _, vma(3) as _, vma(4) as _, vma(5) as _, a(6) as c_int, a(7) as c_int, /*int capsule*/ 1);
            0
        }
        G_POINT_CONTENTS => SV_PointContents(vma(1) as _, a(2) as c_int) as isize,
        G_SET_BRUSH_MODEL => {
            SV_SetBrushModel(out(1, size_of::<sharedEntity_t>()) as _, vms(2));
            0
        }
        G_IN_PVS => SV_inPVS(vma(1) as _, vma(2) as _) as isize,
        G_IN_PVS_IGNORE_PORTALS => SV_inPVSIgnorePortals(vma(1) as _, vma(2) as _) as isize,

        G_SET_CONFIGSTRING => {
            SV_SetConfigstring(a(1) as c_int, vms(2));
            0
        }
        G_GET_CONFIGSTRING => {
            SV_GetConfigstring(a(1) as c_int, vma(2) as _, cnt(2, 3, 1));
            0
        }
        G_SET_USERINFO => {
            SV_SetUserinfo(a(1) as c_int, vms(2));
            0
        }
        G_GET_USERINFO => {
            SV_GetUserinfo(a(1) as c_int, vma(2) as _, cnt(2, 3, 1));
            0
        }
        G_GET_SERVERINFO => {
            SV_GetServerinfo(vma(1) as _, cnt(1, 2, 1));
            0
        }
        G_ADJUST_AREA_PORTAL_STATE => {
            SV_AdjustAreaPortalState(vma(1) as _, a(2) as c_int);
            0
        }
        G_AREAS_CONNECTED => CM_AreasConnected(a(1) as c_int, a(2) as c_int) as isize,

        G_BOT_ALLOCATE_CLIENT => SV_BotAllocateClient() as isize,
        G_BOT_FREE_CLIENT => {
            SV_BotFreeClient(a(1) as c_int);
            0
        }

        G_GET_USERCMD => {
            SV_GetUsercmd(a(1) as c_int, out(2, size_of::<usercmd_t>()) as _);
            0
        }
        G_GET_ENTITY_TOKEN => {
            let s = COM_Parse(&mut sv.entityParsePoint);
            Q_strncpyz(vma(1) as _, s, cnt(1, 2, 1));
            if sv.entityParsePoint.is_null() && *s == 0 {
                0
            } else {
                1
            }
        }

        G_DEBUG_POLYGON_CREATE => {
            BotImport_DebugPolygonCreate(a(1) as c_int, a(2) as c_int, out(3, len(2) * VEC3) as _) as isize
        }
        G_DEBUG_POLYGON_DELETE => {
            BotImport_DebugPolygonDelete(a(1) as c_int);
            0
        }
        G_REAL_TIME => Com_RealTime(out(1, size_of::<qtime_t>()) as _) as isize,
        G_SNAPVECTOR => {
            Sys_SnapVector(out(1, VEC3) as _);
            0
        }

        //====================================
        BOTLIB_SETUP => SV_BotLibSetup() as isize,
        BOTLIB_SHUTDOWN => SV_BotLibShutdown() as isize,
        BOTLIB_LIBVAR_SET => bl!(be().BotLibVarSet, vms(1), vms(2)) as isize,
        BOTLIB_LIBVAR_GET => bl!(be().BotLibVarGet, vms(1), vma(2), cnt(2, 3, 1)) as isize,

        BOTLIB_PC_ADD_GLOBAL_DEFINE => bl!(be().PC_AddGlobalDefine, vms(1)) as isize,
        BOTLIB_PC_LOAD_SOURCE => bl!(be().PC_LoadSourceHandle, vms(1)) as isize,
        BOTLIB_PC_FREE_SOURCE => bl!(be().PC_FreeSourceHandle, a(1)) as isize,
        BOTLIB_PC_READ_TOKEN => bl!(be().PC_ReadTokenHandle, a(1), out(2, size_of::<pc_token_t>())) as isize,
        BOTLIB_PC_SOURCE_FILE_AND_LINE => pc_source_file_and_line(args),

        BOTLIB_START_FRAME => bl!(be().BotLibStartFrame, vmf_(1)) as isize,
        BOTLIB_LOAD_MAP => bl!(be().BotLibLoadMap, vms(1)) as isize,
        BOTLIB_UPDATENTITY => bl!(be().BotLibUpdateEntity, a(1), vma(2)) as isize,
        BOTLIB_TEST => bl!(be().Test, a(1), vms(2), vma(3), vma(4)) as isize,

        BOTLIB_GET_SNAPSHOT_ENTITY => SV_BotGetSnapshotEntity(a(1) as c_int, a(2) as c_int) as isize,
        BOTLIB_GET_CONSOLE_MESSAGE => SV_BotGetConsoleMessage(a(1) as c_int, vma(2) as _, cnt(2, 3, 1)) as isize,
        BOTLIB_USER_COMMAND => {
            let clientNum = a(1) as c_int;
            if clientNum >= 0 && clientNum < (*sv_maxclients).integer {
                SV_ClientThink(svs.clients.offset(clientNum as isize), vma(2) as _);
            }
            0
        }

        BOTLIB_AAS_BBOX_AREAS => bl!(be().aas.AAS_BBoxAreas, vma(1), vma(2), vma(3), cnt(3, 4, INT)) as isize,
        BOTLIB_AAS_AREA_INFO => bl!(be().aas.AAS_AreaInfo, a(1), out(2, AAS_AREAINFO)) as isize,
        BOTLIB_AAS_ALTERNATIVE_ROUTE_GOAL => bl!(
            be().aas.AAS_AlternativeRouteGoals,
            vma(1),
            a(2),
            vma(3),
            a(4),
            a(5),
            vma(6),
            cnt(6, 7, AAS_ALTROUTEGOAL),
            a(8)
        ) as isize,
        BOTLIB_AAS_ENTITY_INFO => {
            bl!(be().aas.AAS_EntityInfo, a(1), out(2, AAS_ENTITYINFO));
            0
        }

        BOTLIB_AAS_INITIALIZED => bl!(be().aas.AAS_Initialized) as isize,
        BOTLIB_AAS_PRESENCE_TYPE_BOUNDING_BOX => {
            bl!(be().aas.AAS_PresenceTypeBoundingBox, a(1), out(2, VEC3), out(3, VEC3));
            0
        }
        BOTLIB_AAS_TIME => FloatAsInt(bl!(be().aas.AAS_Time)) as isize,

        BOTLIB_AAS_POINT_AREA_NUM => bl!(be().aas.AAS_PointAreaNum, vma(1)) as isize,
        BOTLIB_AAS_POINT_REACHABILITY_AREA_INDEX => bl!(be().aas.AAS_PointReachabilityAreaIndex, vma(1)) as isize,
        BOTLIB_AAS_TRACE_AREAS => {
            // areas, and points (if not NULL), for up to maxareas each
            let maxareas = cnt(3, 5, INT).min(cnt(4, 5, VEC3));
            bl!(be().aas.AAS_TraceAreas, vma(1), vma(2), vma(3), vma(4), maxareas) as isize
        }

        BOTLIB_AAS_POINT_CONTENTS => bl!(be().aas.AAS_PointContents, vma(1)) as isize,
        BOTLIB_AAS_NEXT_BSP_ENTITY => bl!(be().aas.AAS_NextBSPEntity, a(1)) as isize,
        BOTLIB_AAS_VALUE_FOR_BSP_EPAIR_KEY => {
            bl!(be().aas.AAS_ValueForBSPEpairKey, a(1), vms(2), vma(3), cnt(3, 4, 1)) as isize
        }
        BOTLIB_AAS_VECTOR_FOR_BSP_EPAIR_KEY => bl!(be().aas.AAS_VectorForBSPEpairKey, a(1), vms(2), out(3, VEC3)) as isize,
        BOTLIB_AAS_FLOAT_FOR_BSP_EPAIR_KEY => bl!(be().aas.AAS_FloatForBSPEpairKey, a(1), vms(2), out(3, INT)) as isize,
        BOTLIB_AAS_INT_FOR_BSP_EPAIR_KEY => bl!(be().aas.AAS_IntForBSPEpairKey, a(1), vms(2), out(3, INT)) as isize,

        BOTLIB_AAS_AREA_REACHABILITY => bl!(be().aas.AAS_AreaReachability, a(1)) as isize,

        BOTLIB_AAS_AREA_TRAVEL_TIME_TO_GOAL_AREA => {
            bl!(be().aas.AAS_AreaTravelTimeToGoalArea, a(1), vma(2), a(3), a(4)) as isize
        }
        BOTLIB_AAS_ENABLE_ROUTING_AREA => bl!(be().aas.AAS_EnableRoutingArea, a(1), a(2)) as isize,
        BOTLIB_AAS_PREDICT_ROUTE => bl!(
            be().aas.AAS_PredictRoute,
            out(1, AAS_PREDICTROUTE),
            a(2),
            vma(3),
            a(4),
            a(5),
            a(6),
            a(7),
            a(8),
            a(9),
            a(10),
            a(11)
        ) as isize,

        BOTLIB_AAS_SWIMMING => bl!(be().aas.AAS_Swimming, vma(1)) as isize,
        BOTLIB_AAS_PREDICT_CLIENT_MOVEMENT => bl!(
            be().aas.AAS_PredictClientMovement,
            out(1, AAS_CLIENTMOVE),
            a(2),
            vma(3),
            a(4),
            a(5),
            vma(6),
            vma(7),
            a(8),
            a(9),
            vmf_(10),
            a(11),
            a(12),
            a(13)
        ) as isize,

        BOTLIB_EA_SAY => {
            bl!(be().ea.EA_Say, a(1), vms(2));
            0
        }
        BOTLIB_EA_SAY_TEAM => {
            bl!(be().ea.EA_SayTeam, a(1), vms(2));
            0
        }
        BOTLIB_EA_COMMAND => {
            bl!(be().ea.EA_Command, a(1), vms(2));
            0
        }

        BOTLIB_EA_ACTION => {
            bl!(be().ea.EA_Action, a(1), a(2));
            -1 // the C breaks out of the switch here
        }
        BOTLIB_EA_GESTURE => {
            bl!(be().ea.EA_Gesture, a(1));
            0
        }
        BOTLIB_EA_TALK => {
            bl!(be().ea.EA_Talk, a(1));
            0
        }
        BOTLIB_EA_ATTACK => {
            bl!(be().ea.EA_Attack, a(1));
            0
        }
        BOTLIB_EA_USE => {
            bl!(be().ea.EA_Use, a(1));
            0
        }
        BOTLIB_EA_RESPAWN => {
            bl!(be().ea.EA_Respawn, a(1));
            0
        }
        BOTLIB_EA_CROUCH => {
            bl!(be().ea.EA_Crouch, a(1));
            0
        }
        BOTLIB_EA_MOVE_UP => {
            bl!(be().ea.EA_MoveUp, a(1));
            0
        }
        BOTLIB_EA_MOVE_DOWN => {
            bl!(be().ea.EA_MoveDown, a(1));
            0
        }
        BOTLIB_EA_MOVE_FORWARD => {
            bl!(be().ea.EA_MoveForward, a(1));
            0
        }
        BOTLIB_EA_MOVE_BACK => {
            bl!(be().ea.EA_MoveBack, a(1));
            0
        }
        BOTLIB_EA_MOVE_LEFT => {
            bl!(be().ea.EA_MoveLeft, a(1));
            0
        }
        BOTLIB_EA_MOVE_RIGHT => {
            bl!(be().ea.EA_MoveRight, a(1));
            0
        }

        BOTLIB_EA_SELECT_WEAPON => {
            bl!(be().ea.EA_SelectWeapon, a(1), a(2));
            0
        }
        BOTLIB_EA_JUMP => {
            bl!(be().ea.EA_Jump, a(1));
            0
        }
        BOTLIB_EA_DELAYED_JUMP => {
            bl!(be().ea.EA_DelayedJump, a(1));
            0
        }
        BOTLIB_EA_MOVE => {
            bl!(be().ea.EA_Move, a(1), vma(2), vmf_(3));
            0
        }
        BOTLIB_EA_VIEW => {
            bl!(be().ea.EA_View, a(1), vma(2));
            0
        }

        BOTLIB_EA_END_REGULAR => {
            bl!(be().ea.EA_EndRegular, a(1), vmf_(2));
            0
        }
        BOTLIB_EA_GET_INPUT => {
            bl!(be().ea.EA_GetInput, a(1), vmf_(2), out(3, size_of::<bot_input_t>()));
            0
        }
        BOTLIB_EA_RESET_INPUT => {
            bl!(be().ea.EA_ResetInput, a(1));
            0
        }

        BOTLIB_AI_LOAD_CHARACTER => bl!(be().ai.BotLoadCharacter, vms(1), vmf_(2)) as isize,
        BOTLIB_AI_FREE_CHARACTER => {
            bl!(be().ai.BotFreeCharacter, a(1));
            0
        }
        BOTLIB_AI_CHARACTERISTIC_FLOAT => FloatAsInt(bl!(be().ai.Characteristic_Float, a(1), a(2))) as isize,
        BOTLIB_AI_CHARACTERISTIC_BFLOAT => {
            FloatAsInt(bl!(be().ai.Characteristic_BFloat, a(1), a(2), vmf_(3), vmf_(4))) as isize
        }
        BOTLIB_AI_CHARACTERISTIC_INTEGER => bl!(be().ai.Characteristic_Integer, a(1), a(2)) as isize,
        BOTLIB_AI_CHARACTERISTIC_BINTEGER => bl!(be().ai.Characteristic_BInteger, a(1), a(2), a(3), a(4)) as isize,
        BOTLIB_AI_CHARACTERISTIC_STRING => {
            bl!(be().ai.Characteristic_String, a(1), a(2), vma(3), cnt(3, 4, 1));
            0
        }

        BOTLIB_AI_ALLOC_CHAT_STATE => bl!(be().ai.BotAllocChatState) as isize,
        BOTLIB_AI_FREE_CHAT_STATE => {
            bl!(be().ai.BotFreeChatState, a(1));
            0
        }
        BOTLIB_AI_QUEUE_CONSOLE_MESSAGE => {
            bl!(be().ai.BotQueueConsoleMessage, a(1), a(2), vms(3));
            0
        }
        BOTLIB_AI_REMOVE_CONSOLE_MESSAGE => {
            bl!(be().ai.BotRemoveConsoleMessage, a(1), a(2));
            0
        }
        BOTLIB_AI_NEXT_CONSOLE_MESSAGE => bl!(be().ai.BotNextConsoleMessage, a(1), out(2, BOT_CONSOLEMESSAGE)) as isize,
        BOTLIB_AI_NUM_CONSOLE_MESSAGE => bl!(be().ai.BotNumConsoleMessages, a(1)) as isize,
        BOTLIB_AI_INITIAL_CHAT => {
            bl!(
                be().ai.BotInitialChat,
                a(1),
                vms(2),
                a(3),
                vms(4),
                vms(5),
                vms(6),
                vms(7),
                vms(8),
                vms(9),
                vms(10),
                vms(11)
            );
            0
        }
        BOTLIB_AI_NUM_INITIAL_CHATS => bl!(be().ai.BotNumInitialChats, a(1), vms(2)) as isize,
        BOTLIB_AI_REPLY_CHAT => bl!(
            be().ai.BotReplyChat,
            a(1),
            vms(2),
            a(3),
            a(4),
            vms(5),
            vms(6),
            vms(7),
            vms(8),
            vms(9),
            vms(10),
            vms(11),
            vms(12)
        ) as isize,
        BOTLIB_AI_CHAT_LENGTH => bl!(be().ai.BotChatLength, a(1)) as isize,
        BOTLIB_AI_ENTER_CHAT => {
            bl!(be().ai.BotEnterChat, a(1), a(2), a(3));
            0
        }
        BOTLIB_AI_GET_CHAT_MESSAGE => {
            bl!(be().ai.BotGetChatMessage, a(1), vma(2), cnt(2, 3, 1));
            0
        }
        BOTLIB_AI_STRING_CONTAINS => bl!(be().ai.StringContains, vms(1), vms(2), a(3)) as isize,
        BOTLIB_AI_FIND_MATCH => bl!(be().ai.BotFindMatch, vms(1), out(2, BOT_MATCH), a(3)) as isize,
        BOTLIB_AI_MATCH_VARIABLE => {
            bl!(be().ai.BotMatchVariable, vma(1), a(2), vma(3), cnt(3, 4, 1));
            0
        }
        BOTLIB_AI_UNIFY_WHITE_SPACES => {
            bl!(be().ai.UnifyWhiteSpaces, vms(1));
            0
        }
        BOTLIB_AI_REPLACE_SYNONYMS => {
            replace_synonyms(args);
            0
        }
        BOTLIB_AI_LOAD_CHAT_FILE => bl!(be().ai.BotLoadChatFile, a(1), vms(2), vms(3)) as isize,
        BOTLIB_AI_SET_CHAT_GENDER => {
            bl!(be().ai.BotSetChatGender, a(1), a(2));
            0
        }
        BOTLIB_AI_SET_CHAT_NAME => {
            bl!(be().ai.BotSetChatName, a(1), vms(2), a(3));
            0
        }

        BOTLIB_AI_RESET_GOAL_STATE => {
            bl!(be().ai.BotResetGoalState, a(1));
            0
        }
        BOTLIB_AI_RESET_AVOID_GOALS => {
            bl!(be().ai.BotResetAvoidGoals, a(1));
            0
        }
        BOTLIB_AI_REMOVE_FROM_AVOID_GOALS => {
            bl!(be().ai.BotRemoveFromAvoidGoals, a(1), a(2));
            0
        }
        BOTLIB_AI_PUSH_GOAL => {
            bl!(be().ai.BotPushGoal, a(1), vma(2));
            0
        }
        BOTLIB_AI_POP_GOAL => {
            bl!(be().ai.BotPopGoal, a(1));
            0
        }
        BOTLIB_AI_EMPTY_GOAL_STACK => {
            bl!(be().ai.BotEmptyGoalStack, a(1));
            0
        }
        BOTLIB_AI_DUMP_AVOID_GOALS => {
            bl!(be().ai.BotDumpAvoidGoals, a(1));
            0
        }
        BOTLIB_AI_DUMP_GOAL_STACK => {
            bl!(be().ai.BotDumpGoalStack, a(1));
            0
        }
        BOTLIB_AI_GOAL_NAME => {
            bl!(be().ai.BotGoalName, a(1), vma(2), cnt(2, 3, 1));
            0
        }
        BOTLIB_AI_GET_TOP_GOAL => bl!(be().ai.BotGetTopGoal, a(1), out(2, BOT_GOAL)) as isize,
        BOTLIB_AI_GET_SECOND_GOAL => bl!(be().ai.BotGetSecondGoal, a(1), out(2, BOT_GOAL)) as isize,
        BOTLIB_AI_CHOOSE_LTG_ITEM => bl!(be().ai.BotChooseLTGItem, a(1), vma(2), vma(3), a(4)) as isize,
        BOTLIB_AI_CHOOSE_NBG_ITEM => {
            bl!(be().ai.BotChooseNBGItem, a(1), vma(2), vma(3), a(4), vma(5), vmf_(6)) as isize
        }
        BOTLIB_AI_TOUCHING_GOAL => bl!(be().ai.BotTouchingGoal, vma(1), vma(2)) as isize,
        BOTLIB_AI_ITEM_GOAL_IN_VIS_BUT_NOT_VISIBLE => {
            bl!(be().ai.BotItemGoalInVisButNotVisible, a(1), vma(2), vma(3), vma(4)) as isize
        }
        BOTLIB_AI_GET_LEVEL_ITEM_GOAL => bl!(be().ai.BotGetLevelItemGoal, a(1), vms(2), out(3, BOT_GOAL)) as isize,
        BOTLIB_AI_GET_NEXT_CAMP_SPOT_GOAL => bl!(be().ai.BotGetNextCampSpotGoal, a(1), out(2, BOT_GOAL)) as isize,
        BOTLIB_AI_GET_MAP_LOCATION_GOAL => bl!(be().ai.BotGetMapLocationGoal, vms(1), out(2, BOT_GOAL)) as isize,
        BOTLIB_AI_AVOID_GOAL_TIME => FloatAsInt(bl!(be().ai.BotAvoidGoalTime, a(1), a(2))) as isize,
        BOTLIB_AI_SET_AVOID_GOAL_TIME => {
            bl!(be().ai.BotSetAvoidGoalTime, a(1), a(2), vmf_(3));
            0
        }
        BOTLIB_AI_INIT_LEVEL_ITEMS => {
            bl!(be().ai.BotInitLevelItems);
            0
        }
        BOTLIB_AI_UPDATE_ENTITY_ITEMS => {
            bl!(be().ai.BotUpdateEntityItems);
            0
        }
        BOTLIB_AI_LOAD_ITEM_WEIGHTS => bl!(be().ai.BotLoadItemWeights, a(1), vms(2)) as isize,
        BOTLIB_AI_FREE_ITEM_WEIGHTS => {
            bl!(be().ai.BotFreeItemWeights, a(1));
            0
        }
        BOTLIB_AI_INTERBREED_GOAL_FUZZY_LOGIC => {
            bl!(be().ai.BotInterbreedGoalFuzzyLogic, a(1), a(2), a(3));
            0
        }
        BOTLIB_AI_SAVE_GOAL_FUZZY_LOGIC => {
            bl!(be().ai.BotSaveGoalFuzzyLogic, a(1), vms(2));
            0
        }
        BOTLIB_AI_MUTATE_GOAL_FUZZY_LOGIC => {
            bl!(be().ai.BotMutateGoalFuzzyLogic, a(1), vmf_(2));
            0
        }
        BOTLIB_AI_ALLOC_GOAL_STATE => bl!(be().ai.BotAllocGoalState, a(1)) as isize,
        BOTLIB_AI_FREE_GOAL_STATE => {
            bl!(be().ai.BotFreeGoalState, a(1));
            0
        }

        BOTLIB_AI_RESET_MOVE_STATE => {
            bl!(be().ai.BotResetMoveState, a(1));
            0
        }
        BOTLIB_AI_ADD_AVOID_SPOT => {
            bl!(be().ai.BotAddAvoidSpot, a(1), vma(2), vmf_(3), a(4));
            0
        }
        BOTLIB_AI_MOVE_TO_GOAL => {
            bl!(be().ai.BotMoveToGoal, out(1, BOT_MOVERESULT), a(2), vma(3), a(4));
            0
        }
        BOTLIB_AI_MOVE_IN_DIRECTION => bl!(be().ai.BotMoveInDirection, a(1), vma(2), vmf_(3), a(4)) as isize,
        BOTLIB_AI_RESET_AVOID_REACH => {
            bl!(be().ai.BotResetAvoidReach, a(1));
            0
        }
        BOTLIB_AI_RESET_LAST_AVOID_REACH => {
            bl!(be().ai.BotResetLastAvoidReach, a(1));
            0
        }
        BOTLIB_AI_REACHABILITY_AREA => bl!(be().ai.BotReachabilityArea, vma(1), a(2)) as isize,
        BOTLIB_AI_MOVEMENT_VIEW_TARGET => {
            bl!(be().ai.BotMovementViewTarget, a(1), vma(2), a(3), vmf_(4), out(5, VEC3)) as isize
        }
        BOTLIB_AI_PREDICT_VISIBLE_POSITION => {
            bl!(be().ai.BotPredictVisiblePosition, vma(1), a(2), vma(3), a(4), out(5, VEC3)) as isize
        }
        BOTLIB_AI_ALLOC_MOVE_STATE => bl!(be().ai.BotAllocMoveState) as isize,
        BOTLIB_AI_FREE_MOVE_STATE => {
            bl!(be().ai.BotFreeMoveState, a(1));
            0
        }
        BOTLIB_AI_INIT_MOVE_STATE => {
            bl!(be().ai.BotInitMoveState, a(1), vma(2));
            0
        }

        BOTLIB_AI_CHOOSE_BEST_FIGHT_WEAPON => bl!(be().ai.BotChooseBestFightWeapon, a(1), vma(2)) as isize,
        BOTLIB_AI_GET_WEAPON_INFO => {
            bl!(be().ai.BotGetWeaponInfo, a(1), a(2), out(3, WEAPONINFO));
            0
        }
        BOTLIB_AI_LOAD_WEAPON_WEIGHTS => bl!(be().ai.BotLoadWeaponWeights, a(1), vms(2)) as isize,
        BOTLIB_AI_ALLOC_WEAPON_STATE => bl!(be().ai.BotAllocWeaponState) as isize,
        BOTLIB_AI_FREE_WEAPON_STATE => {
            bl!(be().ai.BotFreeWeaponState, a(1));
            0
        }
        BOTLIB_AI_RESET_WEAPON_STATE => {
            bl!(be().ai.BotResetWeaponState, a(1));
            0
        }

        BOTLIB_AI_GENETIC_PARENTS_AND_CHILD_SELECTION => {
            // the ranks are read only for up to 256 bots
            let ranks = out(2, len(1).min(256) * INT);
            bl!(be().ai.GeneticParentsAndChildSelection, a(1), ranks, out(3, INT), out(4, INT), out(5, INT)) as isize
        }

        TRAP_MEMSET => {
            if a(3) >= 0 {
                memset(out(1, len(3)), a(2) as c_int, len(3));
            }
            0
        }

        TRAP_MEMCPY => {
            if a(3) >= 0 {
                memcpy(out(1, len(3)), out(2, len(3)), len(3));
            }
            0
        }

        TRAP_STRNCPY => {
            if a(3) >= 0 {
                strncpy(out(1, len(3)) as *mut c_char, VM_ArgString(args, 2, len(3)), len(3));
            }
            a(1)
        }

        TRAP_SIN => FloatAsInt((vmf_(1) as f64).sin() as f32) as isize,

        TRAP_COS => FloatAsInt((vmf_(1) as f64).cos() as f32) as isize,

        TRAP_ATAN2 => FloatAsInt((vmf_(1) as f64).atan2(vmf_(2) as f64) as f32) as isize,

        TRAP_SQRT => FloatAsInt((vmf_(1) as f64).sqrt() as f32) as isize,

        TRAP_MATRIXMULTIPLY => {
            MatrixMultiply(vma(1) as _, vma(2) as _, out(3, 3 * VEC3) as _);
            0
        }

        TRAP_ANGLEVECTORS => {
            AngleVectors(vma(1) as _, out(2, VEC3) as _, out(3, VEC3) as _, out(4, VEC3) as _);
            0
        }

        TRAP_PERPENDICULARVECTOR => {
            PerpendicularVector(out(1, VEC3) as _, vma(2) as _);
            0
        }

        TRAP_FLOOR => FloatAsInt((vmf_(1) as f64).floor() as f32) as isize,

        TRAP_CEIL => FloatAsInt((vmf_(1) as f64).ceil() as f32) as isize,

        _ => {
            // %i reads an int: the C passes the intptr_t, so the low 32 bits
            Com_Error(ERR_DROP as c_int, c!("Bad game system trap: %i"), a(0) as c_int);
        }
    }
}

/// Called every time a map changes
#[no_mangle]
pub unsafe extern "C" fn SV_ShutdownGameProgs() {
    if gvm.is_null() {
        return;
    }
    VM_Call(gvm, GAME_SHUTDOWN as c_int, 0 as c_int);
    VM_Free(gvm);
    gvm = null_mut();
}

/// Called for both a full init and a restart
pub(crate) unsafe fn SV_InitGameVM(restart: c_int) {
    // start the entity parsing at the beginning
    sv.entityParsePoint = CM_EntityString();

    // clear all gentity pointers that might still be set from
    // a previous level
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=522
    //   now done before GAME_INIT call
    for i in 0..(*sv_maxclients).integer {
        (*svs.clients.offset(i as isize)).gentity = null_mut();
    }

    // use the current msec count for a random seed
    // init for this gamestate
    VM_Call(gvm, GAME_INIT as c_int, svs.time, Com_Milliseconds(), restart);
}

/// Called on a map_restart, but not on a normal map change
pub(crate) unsafe fn SV_RestartGameProgs() {
    if gvm.is_null() {
        return;
    }
    VM_Call(gvm, GAME_SHUTDOWN as c_int, 1 as c_int);

    // do a restart instead of a free
    gvm = VM_Restart(gvm);
    if gvm.is_null() {
        // bk001212 - as done below
        Com_Error(ERR_FATAL as c_int, c!("VM_Restart on game failed"));
    }

    SV_InitGameVM(1);
}

/// Called on a normal map change, not on a map_restart
pub(crate) unsafe fn SV_InitGameProgs() {
    //FIXME these are temp while I make bots run in vm
    let var = Cvar_Get(c!("bot_enable"), c!("1"), CVAR_LATCH);
    if !var.is_null() {
        bot_enable = (*var).integer;
    } else {
        bot_enable = 0;
    }

    // load the dll or bytecode
    gvm = VM_Create(c!("qagame"), Some(SV_GameSystemCalls), c_ftoi(Cvar_VariableValue(c!("vm_game"))));
    if gvm.is_null() {
        Com_Error(ERR_FATAL as c_int, c!("VM_Create on game failed"));
    }

    SV_InitGameVM(0);
}

/// See if the current console command is claimed by the game
#[no_mangle]
pub unsafe extern "C" fn SV_GameCommand() -> qboolean {
    if sv.state != SS_GAME {
        return qfalse;
    }

    VM_Call(gvm, GAME_CONSOLE_COMMAND as c_int) as qboolean
}

