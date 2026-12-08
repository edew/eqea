//! sv_bot.c: the server side of the bots: bot client slots, the botlib's
//! imports (`BotImport_*`: print, traces, memory, files, debug polygons),
//! loading the botlib (`SV_BotInitBotLib`), and the calls the game makes
//! for its bots (console messages, snapshot entities).
//!
//! Undefined in the C, stopped at the bound here:
//! - `BotImport_Print` `vsprintf`s into `char str[2048]`; `vsnprintf`
//!   here (cut at 2047 bytes).
//! - The debug polygons hold 128 points: `BotImport_DebugPolygonCreate`
//!   and `BotImport_DebugPolygonShow` with more (or fewer than 0) points
//!   overrun them; here Create returns 0 (no polygon) and Show does
//!   nothing. Show and Delete index `debugpolygons[id]` unchecked (Delete's
//!   id comes from the game, G_DEBUG_POLYGON_DELETE); an id outside
//!   `[0, bot_maxdebugpolys)` does nothing here.
//! - `BotClientCommand`, `SV_BotGetConsoleMessage` and
//!   `SV_BotGetSnapshotEntity` index `svs.clients[client]` with a number
//!   from the botlib or the game, unchecked: out of `[0, sv_maxclients)`
//!   they do nothing / return qfalse / return -1 here.
//! - `BotDrawDebugPolygons` with bot_debug set reads
//!   `svs.clients[0].gentity->r` without checking it; with no gentity the
//!   botlib Test call is skipped here.
//!
//! `assert(botlib_export)` in SV_BotInitBotLib aborts only without
//! NDEBUG: here only with debug assertions.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;

use q3shared::c;
use q3shared::libc::vsnprintf;
use q3shared::q_math::{RadiusFromBounds, VectorNormalize};
use q3shared::q_shared::Q_strncpyz;
use q3shared::variadic::VaList;
use qcommon::cm::load::{CM_EntityString, CM_InlineModel, CM_ModelBounds};
use qcommon::common::{Com_Error, Com_Printf, Hunk_Alloc, Hunk_CheckMark, Z_AvailableMemory, Z_Free, Z_Malloc, Z_TagMalloc};
use qcommon::cvar::{Cvar_Get, Cvar_VariableIntegerValue, Cvar_VariableValue};
use qcommon::files::{FS_FCloseFile, FS_FOpenFileByMode, FS_Read2, FS_Seek, FS_Write};
use qcommon::net_chan::NA_BOT;
use qcommon::vm::VM_Call;

use crate::engine::{GetBotLibAPI, Sys_CheckCD};
use crate::sv_client::SV_ExecuteClientCommand;
use crate::sv_game::{botlib_export, SV_GentityNum, SV_inPVS};
use crate::sv_main::*;
use crate::sv_world::{SV_ClipToEntity, SV_PointContents, SV_Trace};
use crate::types::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct bot_debugpoly_t {
    pub inuse: c_int,
    pub color: c_int,
    pub numPoints: c_int,
    pub points: [vec3_t; 128],
}

pub static mut debugpolygons: *mut bot_debugpoly_t = null_mut();
#[no_mangle]
pub static mut bot_maxdebugpolys: c_int = 0;

#[no_mangle]
pub static mut bot_enable: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn SV_BotAllocateClient() -> c_int {
    // find a client slot
    let mut i = 0;
    let mut cl = svs.clients;
    while i < (*sv_maxclients).integer {
        if (*cl).state == CS_FREE {
            break;
        }
        i += 1;
        cl = cl.add(1);
    }

    if i == (*sv_maxclients).integer {
        return -1;
    }

    (*cl).gentity = SV_GentityNum(i);
    (*(*cl).gentity).s.number = i;
    (*cl).state = CS_ACTIVE;
    (*cl).lastPacketTime = svs.time;
    (*cl).netchan.remoteAddress.type_ = NA_BOT;
    (*cl).rate = 16384;

    i
}

#[no_mangle]
pub unsafe extern "C" fn SV_BotFreeClient(clientNum: c_int) {
    if clientNum < 0 || clientNum >= (*sv_maxclients).integer {
        Com_Error(ERR_DROP as c_int, c!("SV_BotFreeClient: bad clientNum: %i"), clientNum);
    }
    let cl = &mut *svs.clients.offset(clientNum as isize);
    cl.state = CS_FREE;
    cl.name[0] = 0;
    if !cl.gentity.is_null() {
        (*cl.gentity).r.svFlags &= !SVF_BOT;
    }
}

/// BotDrawDebugPolygons' static cvars.
pub static mut BotDrawDebugPolygons_cvars: [*mut cvar_t; 4] = [null_mut(); 4];

#[no_mangle]
pub unsafe extern "C" fn BotDrawDebugPolygons(
    drawPoly: Option<unsafe extern "C" fn(color: c_int, numPoints: c_int, points: *mut f32)>,
    _value: c_int,
) {
    let [bot_debug, bot_groundonly, bot_reachability, bot_highlightarea] = &mut BotDrawDebugPolygons_cvars;

    if debugpolygons.is_null() {
        return;
    }
    //bot debugging
    if bot_debug.is_null() {
        *bot_debug = Cvar_Get(c!("bot_debug"), c!("0"), 0);
    }
    //
    if bot_enable != 0 && (**bot_debug).integer != 0 {
        //show reachabilities
        if bot_reachability.is_null() {
            *bot_reachability = Cvar_Get(c!("bot_reachability"), c!("0"), 0);
        }
        //show ground faces only
        if bot_groundonly.is_null() {
            *bot_groundonly = Cvar_Get(c!("bot_groundonly"), c!("1"), 0);
        }
        //get the hightlight area
        if bot_highlightarea.is_null() {
            *bot_highlightarea = Cvar_Get(c!("bot_highlightarea"), c!("0"), 0);
        }
        //
        let mut parm0 = 0;
        if (*svs.clients).lastUsercmd.buttons & BUTTON_ATTACK != 0 {
            parm0 |= 1;
        }
        if (**bot_reachability).integer != 0 {
            parm0 |= 2;
        }
        if (**bot_groundonly).integer != 0 {
            parm0 |= 4;
        }
        ((*botlib_export).BotLibVarSet.unwrap())(c!("bot_highlightarea") as *mut c_char, (**bot_highlightarea).string);
        let gent = (*svs.clients).gentity;
        if !gent.is_null() {
            ((*botlib_export).Test.unwrap())(
                parm0,
                null_mut(),
                (*gent).r.currentOrigin.as_mut_ptr(),
                (*gent).r.currentAngles.as_mut_ptr(),
            );
        }
    } //end if
    //draw all debug polys
    for i in 0..bot_maxdebugpolys {
        let poly = &mut *debugpolygons.offset(i as isize);
        if poly.inuse == 0 {
            continue;
        }
        (drawPoly.unwrap())(poly.color, poly.numPoints, poly.points.as_mut_ptr() as *mut f32);
        //Com_Printf("poly %i, numpoints = %d\n", i, poly->numPoints);
    }
}

unsafe extern "C" fn bot_import_print_v(type_: c_int, fmt: *const c_char, ap: VaList) {
    let mut str = [0 as c_char; 2048];

    vsnprintf(str.as_mut_ptr(), str.len(), fmt, ap);

    match type_ {
        PRT_MESSAGE => {
            Com_Printf(c!("%s"), str.as_ptr());
        }
        PRT_WARNING => {
            Com_Printf(c!("^3Warning: %s"), str.as_ptr());
        }
        PRT_ERROR => {
            Com_Printf(c!("^1Error: %s"), str.as_ptr());
        }
        PRT_FATAL => {
            Com_Printf(c!("^1Fatal: %s"), str.as_ptr());
        }
        PRT_EXIT => {
            Com_Error(ERR_DROP as c_int, c!("^1Exit: %s"), str.as_ptr());
        }
        _ => {
            Com_Printf(c!("unknown print type\n"));
        }
    }
}

pub mod entry {
    q3shared::variadic!(BotImport_Print / 2 => super::bot_import_print_v);
}

extern "C" {
    pub fn BotImport_Print(type_: c_int, fmt: *mut c_char, ...);
}

/// Copies a trace_t into the botlib's bsp_trace_t, as both BotImport
/// traces do.
unsafe fn copy_trace(bsptrace: *mut bsp_trace_t, trace: &trace_t) {
    let b = &mut *bsptrace;
    //copy the trace information
    b.allsolid = trace.allsolid;
    b.startsolid = trace.startsolid;
    b.fraction = trace.fraction;
    b.endpos = trace.endpos;
    b.plane.dist = trace.plane.dist;
    b.plane.normal = trace.plane.normal;
    b.plane.signbits = trace.plane.signbits;
    b.plane.type_ = trace.plane.type_;
    b.surface.value = trace.surfaceFlags;
    b.ent = trace.entityNum;
    b.exp_dist = 0.0;
    b.sidenum = 0;
    b.contents = 0;
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_Trace(
    bsptrace: *mut bsp_trace_t,
    start: *mut f32,
    mins: *mut f32,
    maxs: *mut f32,
    end: *mut f32,
    passent: c_int,
    contentmask: c_int,
) {
    let mut trace: trace_t = std::mem::zeroed();

    SV_Trace(&mut trace, start, mins, maxs, end, passent, contentmask, 0);
    copy_trace(bsptrace, &trace);
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_EntityTrace(
    bsptrace: *mut bsp_trace_t,
    start: *mut f32,
    mins: *mut f32,
    maxs: *mut f32,
    end: *mut f32,
    entnum: c_int,
    contentmask: c_int,
) {
    let mut trace: trace_t = std::mem::zeroed();

    SV_ClipToEntity(&mut trace, start, mins, maxs, end, entnum, contentmask, 0);
    copy_trace(bsptrace, &trace);
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_PointContents(point: *mut f32) -> c_int {
    SV_PointContents(point, -1)
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_inPVS(p1: *mut f32, p2: *mut f32) -> c_int {
    SV_inPVS(p1, p2)
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_BSPEntityData() -> *mut c_char {
    CM_EntityString()
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_BSPModelMinsMaxsOrigin(
    modelnum: c_int,
    angles: *mut f32,
    outmins: *mut f32,
    outmaxs: *mut f32,
    origin: *mut f32,
) {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];

    let h = CM_InlineModel(modelnum);
    CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr());
    //if the model is rotated
    if *angles != 0.0 || *angles.add(1) != 0.0 || *angles.add(2) != 0.0 {
        // expand for rotation

        let max = RadiusFromBounds(mins.as_ptr(), maxs.as_ptr());
        for i in 0..3 {
            mins[i] = -max;
            maxs[i] = max;
        }
    }
    if !outmins.is_null() {
        *(outmins as *mut vec3_t) = mins;
    }
    if !outmaxs.is_null() {
        *(outmaxs as *mut vec3_t) = maxs;
    }
    if !origin.is_null() {
        *(origin as *mut vec3_t) = [0.0; 3];
    }
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_GetMemory(size: c_int) -> *mut c_void {
    Z_TagMalloc(size, TAG_BOTLIB as c_int)
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_FreeMemory(ptr: *mut c_void) {
    Z_Free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_HunkAlloc(size: c_int) -> *mut c_void {
    if Hunk_CheckMark() != 0 {
        Com_Error(ERR_DROP as c_int, c!("SV_Bot_HunkAlloc: Alloc with marks already set\n"));
    }
    Hunk_Alloc(size, h_high as c_int)
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_DebugPolygonCreate(color: c_int, numPoints: c_int, points: *mut vec3_t) -> c_int {
    if debugpolygons.is_null() {
        return 0;
    }

    let mut i = 1;
    while i < bot_maxdebugpolys {
        if (*debugpolygons.offset(i as isize)).inuse == 0 {
            break;
        }
        i += 1;
    }
    if i >= bot_maxdebugpolys {
        return 0;
    }
    if !(0..=128).contains(&numPoints) {
        return 0; // the C overruns points[128]: see the module doc
    }
    let poly = &mut *debugpolygons.offset(i as isize);
    poly.inuse = 1;
    poly.color = color;
    poly.numPoints = numPoints;
    std::ptr::copy_nonoverlapping(points as *const vec3_t, poly.points.as_mut_ptr(), numPoints as usize);
    //
    i
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_DebugPolygonShow(id: c_int, color: c_int, numPoints: c_int, points: *mut vec3_t) {
    if debugpolygons.is_null() {
        return;
    }
    if id < 0 || id >= bot_maxdebugpolys || !(0..=128).contains(&numPoints) {
        return; // see the module doc
    }
    let poly = &mut *debugpolygons.offset(id as isize);
    poly.inuse = 1;
    poly.color = color;
    poly.numPoints = numPoints;
    std::ptr::copy_nonoverlapping(points as *const vec3_t, poly.points.as_mut_ptr(), numPoints as usize);
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_DebugPolygonDelete(id: c_int) {
    if debugpolygons.is_null() {
        return;
    }
    if id < 0 || id >= bot_maxdebugpolys {
        return; // see the module doc
    }
    (*debugpolygons.offset(id as isize)).inuse = 0;
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_DebugLineCreate() -> c_int {
    let mut points: [vec3_t; 1] = [[0.0; 3]; 1];
    BotImport_DebugPolygonCreate(0, 0, points.as_mut_ptr())
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_DebugLineDelete(line: c_int) {
    BotImport_DebugPolygonDelete(line);
}

#[no_mangle]
pub unsafe extern "C" fn BotImport_DebugLineShow(line: c_int, start: *mut f32, end: *mut f32, color: c_int) {
    let mut points: [vec3_t; 4] = [[0.0; 3]; 4];
    let mut dir: vec3_t = [0.0; 3];
    let mut cross: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];
    let start = &*(start as *const vec3_t);
    let end = &*(end as *const vec3_t);

    points[0] = *start;
    points[1] = *start;
    //points[1][2] -= 2;
    points[2] = *end;
    //points[2][2] -= 2;
    points[3] = *end;

    for k in 0..3 {
        dir[k] = end[k] - start[k];
    }
    VectorNormalize(dir.as_mut_ptr());
    let dot = dir[0] * up[0] + dir[1] * up[1] + dir[2] * up[2];
    if dot as f64 > 0.99 || (dot as f64) < -0.99 {
        cross = [1.0, 0.0, 0.0];
    } else {
        cross[0] = dir[1] * up[2] - dir[2] * up[1];
        cross[1] = dir[2] * up[0] - dir[0] * up[2];
        cross[2] = dir[0] * up[1] - dir[1] * up[0];
    }

    VectorNormalize(cross.as_mut_ptr());

    let ma = |p: &mut vec3_t, s: f32| {
        for k in 0..3 {
            p[k] += cross[k] * s;
        }
    };
    ma(&mut points[0], 2.0);
    ma(&mut points[1], -2.0);
    ma(&mut points[2], -2.0);
    ma(&mut points[3], 2.0);

    BotImport_DebugPolygonShow(line, color, 4, points.as_mut_ptr());
}

#[no_mangle]
pub unsafe extern "C" fn BotClientCommand(client: c_int, command: *mut c_char) {
    if client < 0 || client >= (*sv_maxclients).integer {
        return; // see the module doc
    }
    SV_ExecuteClientCommand(svs.clients.offset(client as isize), command, 1);
}

#[no_mangle]
pub unsafe extern "C" fn SV_BotFrame(time: c_int) {
    if bot_enable == 0 {
        return;
    }
    //NOTE: maybe the game is already shutdown
    if gvm.is_null() {
        return;
    }
    VM_Call(gvm, BOTAI_START_FRAME as c_int, time);
}

#[no_mangle]
pub unsafe extern "C" fn SV_BotLibSetup() -> c_int {
    if bot_enable == 0 {
        return 0;
    }

    if botlib_export.is_null() {
        Com_Printf(c!("^1Error: SV_BotLibSetup without SV_BotInitBotLib\n"));
        return -1;
    }

    ((*botlib_export).BotLibSetup.unwrap())()
}

/// Called when either the entire server is being killed, or
/// it is changing to a different game directory.
#[no_mangle]
pub unsafe extern "C" fn SV_BotLibShutdown() -> c_int {
    if botlib_export.is_null() {
        return -1;
    }

    ((*botlib_export).BotLibShutdown.unwrap())()
}

#[no_mangle]
pub unsafe extern "C" fn SV_BotInitCvars() {
    Cvar_Get(c!("bot_enable"), c!("1"), 0); //enable the bot
    Cvar_Get(c!("bot_developer"), c!("0"), CVAR_CHEAT); //bot developer mode
    Cvar_Get(c!("bot_debug"), c!("0"), CVAR_CHEAT); //enable bot debugging
    Cvar_Get(c!("bot_maxdebugpolys"), c!("2"), 0); //maximum number of debug polys
    Cvar_Get(c!("bot_groundonly"), c!("1"), 0); //only show ground faces of areas
    Cvar_Get(c!("bot_reachability"), c!("0"), 0); //show all reachabilities to other areas
    Cvar_Get(c!("bot_visualizejumppads"), c!("0"), CVAR_CHEAT); //show jumppads
    Cvar_Get(c!("bot_forceclustering"), c!("0"), 0); //force cluster calculations
    Cvar_Get(c!("bot_forcereachability"), c!("0"), 0); //force reachability calculations
    Cvar_Get(c!("bot_forcewrite"), c!("0"), 0); //force writing aas file
    Cvar_Get(c!("bot_aasoptimize"), c!("0"), 0); //no aas file optimisation
    Cvar_Get(c!("bot_saveroutingcache"), c!("0"), 0); //save routing cache
    Cvar_Get(c!("bot_thinktime"), c!("100"), CVAR_CHEAT); //msec the bots thinks
    Cvar_Get(c!("bot_reloadcharacters"), c!("0"), 0); //reload the bot characters each time
    Cvar_Get(c!("bot_testichat"), c!("0"), 0); //test ichats
    Cvar_Get(c!("bot_testrchat"), c!("0"), 0); //test rchats
    Cvar_Get(c!("bot_testsolid"), c!("0"), CVAR_CHEAT); //test for solid areas
    Cvar_Get(c!("bot_testclusters"), c!("0"), CVAR_CHEAT); //test the AAS clusters
    Cvar_Get(c!("bot_fastchat"), c!("0"), 0); //fast chatting bots
    Cvar_Get(c!("bot_nochat"), c!("0"), 0); //disable chats
    Cvar_Get(c!("bot_pause"), c!("0"), CVAR_CHEAT); //pause the bots thinking
    Cvar_Get(c!("bot_report"), c!("0"), CVAR_CHEAT); //get a full report in ctf
    Cvar_Get(c!("bot_grapple"), c!("0"), 0); //enable grapple
    Cvar_Get(c!("bot_rocketjump"), c!("1"), 0); //enable rocket jumping
    Cvar_Get(c!("bot_challenge"), c!("0"), 0); //challenging bot
    Cvar_Get(c!("bot_minplayers"), c!("0"), 0); //minimum players in a team or the game
    Cvar_Get(c!("bot_interbreedchar"), c!(""), CVAR_CHEAT); //bot character used for interbreeding
    Cvar_Get(c!("bot_interbreedbots"), c!("10"), CVAR_CHEAT); //number of bots used for interbreeding
    Cvar_Get(c!("bot_interbreedcycle"), c!("20"), CVAR_CHEAT); //bot interbreeding cycle
    Cvar_Get(c!("bot_interbreedwrite"), c!(""), CVAR_CHEAT); //write interbreeded bots to this file
}

/// A function pointer for a botlib import slot whose C prototype spells
/// its parameter types differently from the Rust function's (vec3_t,
/// const, fileHandle_t): the ABI is the same.
macro_rules! fp {
    ($f:expr) => {
        Some(std::mem::transmute::<*const (), _>($f as *const ()))
    };
}

#[no_mangle]
pub unsafe extern "C" fn SV_BotInitBotLib() {
    let mut botlib_import: botlib_import_t = std::mem::zeroed();

    if Cvar_VariableValue(c!("fs_restrict")) == 0.0 && Sys_CheckCD() == 0 {
        Com_Error(ERR_NEED_CD as c_int, c!("Game CD not in drive"));
    }

    if !debugpolygons.is_null() {
        Z_Free(debugpolygons as *mut c_void);
    }
    bot_maxdebugpolys = Cvar_VariableIntegerValue(c!("bot_maxdebugpolys"));
    debugpolygons =
        Z_Malloc((std::mem::size_of::<bot_debugpoly_t>() as c_int).wrapping_mul(bot_maxdebugpolys)) as *mut bot_debugpoly_t;

    botlib_import.Print = fp!(entry::BotImport_Print as unsafe extern "C" fn());
    botlib_import.Trace = fp!(BotImport_Trace as unsafe extern "C" fn(_, _, _, _, _, _, _));
    botlib_import.EntityTrace = fp!(BotImport_EntityTrace as unsafe extern "C" fn(_, _, _, _, _, _, _));
    botlib_import.PointContents = fp!(BotImport_PointContents as unsafe extern "C" fn(_) -> _);
    botlib_import.inPVS = fp!(BotImport_inPVS as unsafe extern "C" fn(_, _) -> _);
    botlib_import.BSPEntityData = fp!(BotImport_BSPEntityData as unsafe extern "C" fn() -> _);
    botlib_import.BSPModelMinsMaxsOrigin = fp!(BotImport_BSPModelMinsMaxsOrigin as unsafe extern "C" fn(_, _, _, _, _));
    botlib_import.BotClientCommand = fp!(BotClientCommand as unsafe extern "C" fn(_, _));

    //memory management
    botlib_import.GetMemory = fp!(BotImport_GetMemory as unsafe extern "C" fn(_) -> _);
    botlib_import.FreeMemory = fp!(BotImport_FreeMemory as unsafe extern "C" fn(_));
    botlib_import.AvailableMemory = fp!(Z_AvailableMemory as unsafe extern "C" fn() -> _);
    botlib_import.HunkAlloc = fp!(BotImport_HunkAlloc as unsafe extern "C" fn(_) -> _);

    // file system access
    botlib_import.FS_FOpenFile = fp!(FS_FOpenFileByMode as unsafe extern "C" fn(_, _, _) -> _);
    botlib_import.FS_Read = fp!(FS_Read2 as unsafe extern "C" fn(_, _, _) -> _);
    botlib_import.FS_Write = fp!(FS_Write as unsafe extern "C" fn(_, _, _) -> _);
    botlib_import.FS_FCloseFile = fp!(FS_FCloseFile as unsafe extern "C" fn(_));
    botlib_import.FS_Seek = fp!(FS_Seek as unsafe extern "C" fn(_, _, _) -> _);

    //debug lines
    botlib_import.DebugLineCreate = fp!(BotImport_DebugLineCreate as unsafe extern "C" fn() -> _);
    botlib_import.DebugLineDelete = fp!(BotImport_DebugLineDelete as unsafe extern "C" fn(_));
    botlib_import.DebugLineShow = fp!(BotImport_DebugLineShow as unsafe extern "C" fn(_, _, _, _));

    //debug polygons
    botlib_import.DebugPolygonCreate = fp!(BotImport_DebugPolygonCreate as unsafe extern "C" fn(_, _, _) -> _);
    botlib_import.DebugPolygonDelete = fp!(BotImport_DebugPolygonDelete as unsafe extern "C" fn(_));

    botlib_export = GetBotLibAPI(BOTLIB_API_VERSION, &mut botlib_import) as *mut botlib_export_t;
    if cfg!(debug_assertions) && botlib_export.is_null() {
        // assert(botlib_export); 	// bk001129 - somehow we end up with a zero import.
        std::process::abort();
    }
}

//
//  * * * BOT AI CODE IS BELOW THIS POINT * * *
//

#[no_mangle]
pub unsafe extern "C" fn SV_BotGetConsoleMessage(client: c_int, buf: *mut c_char, size: c_int) -> c_int {
    if client < 0 || client >= (*sv_maxclients).integer {
        return 0; // see the module doc
    }
    let cl = &mut *svs.clients.offset(client as isize);
    cl.lastPacketTime = svs.time;

    if cl.reliableAcknowledge == cl.reliableSequence {
        return 0;
    }

    cl.reliableAcknowledge = cl.reliableAcknowledge.wrapping_add(1);
    let index = (cl.reliableAcknowledge & (MAX_RELIABLE_COMMANDS - 1)) as usize;

    if cl.reliableCommands[index][0] == 0 {
        return 0;
    }

    Q_strncpyz(buf, cl.reliableCommands[index].as_ptr(), size);
    1
}

#[no_mangle]
pub unsafe extern "C" fn SV_BotGetSnapshotEntity(client: c_int, sequence: c_int) -> c_int {
    if client < 0 || client >= (*sv_maxclients).integer {
        return -1; // see the module doc
    }
    let cl = &*svs.clients.offset(client as isize);
    let frame = &cl.frames[(cl.netchan.outgoingSequence & PACKET_MASK) as usize];
    if sequence < 0 || sequence >= frame.num_entities {
        return -1;
    }
    (*svs.snapshotEntities.offset((frame.first_entity.wrapping_add(sequence) % svs.numSnapshotEntities) as isize)).number
}
