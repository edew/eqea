//! sv_bot.c: the server side of the bots: bot client slots, the botlib's
//! imports (`BotImport_*`: print, traces, memory, files, debug polygons;
//! q3botlib's `BotImport` trait, `SV_BOT_IMPORT`), loading the botlib
//! (`SV_BotInitBotLib`), and the calls the game makes for its bots
//! (console messages, snapshot entities).
//!
//! Undefined in the C, stopped at the bound here:
//! - `BotImport_Print` `vsprintf`s into `char str[2048]`; the botlib
//!   formats into 2048 bytes here (cut at 2047 bytes) and hands over the
//!   text.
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
//! The debug polygons (a `Vec`, bot_maxdebugpolys long, for the C's
//! Z_Malloc'd array) and `bot_enable` are [`BotState`], in the [`BOT`]
//! Global: the botlib's imports reach it from inside botlib calls, which
//! the game makes, so it is apart from the server's state.
//!
//! `assert(botlib_export)` in SV_BotInitBotLib aborts only without
//! NDEBUG: here only with debug assertions.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::com_err;
use q3shared::error::{ComResult, OrRaise};
use std::ffi::{c_char, c_int, c_long, c_void, CStr};
use std::ptr::null_mut;

use q3shared::global::Global;

use q3botlib::be_interface::BotImport;
use q3shared::c;
use q3shared::cvar::{CvarCell, CvarRef};
use q3shared::q_math::{RadiusFromBounds, VectorNormalize};
use q3shared::q_shared::Q_strncpyz;
use qcommon::cm::load::{CM_EntityString, CM_InlineModel, CM_ModelBounds};
use qcommon::common::{Hunk_Alloc, Hunk_CheckMark, Z_AvailableMemory, Z_Free, Z_TagMalloc};
use qcommon::cvar::{Cvar_Get, Cvar_VariableIntegerValue};
use qcommon::files::{FS_FCloseFile, FS_FOpenFileByMode, FS_Read2, FS_Seek, FS_Write};
use qcommon::net_chan::NA_BOT;
use qcommon::vm::vm_call;

use crate::state::state;
use crate::sv_client::SV_ExecuteClientCommand;
use crate::sv_game::{botlib, SV_GentityNum, SV_inPVS, BOTLIB};
use crate::sv_main::*;
use crate::sv_world::{point_contents, trace, SV_ClipToEntity};
use q3types::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct bot_debugpoly_t {
    pub inuse: c_int,
    pub color: c_int,
    pub numPoints: c_int,
    pub points: [vec3_t; 128],
}

/// The bots' state.
pub struct BotState {
    /// bot_maxdebugpolys of them, from SV_BotInitBotLib on (None before:
    /// the C's NULL)
    pub debugpolygons: Option<Vec<bot_debugpoly_t>>,
    pub bot_enable: c_int,
}

pub static BOT: Global<BotState> = Global::new(BotState { debugpolygons: None, bot_enable: 0 });

pub unsafe fn SV_BotAllocateClient() -> c_int {
    let st = state();
    // find a client slot
    let mut i = 0;
    while i < sv_maxclients.get().integer() {
        if st.svs.clients[i as usize].state == CS_FREE {
            break;
        }
        i += 1;
    }

    if i == sv_maxclients.get().integer() {
        return -1;
    }

    let time = st.svs.time;
    let gent = SV_GentityNum(&st.sv, i);
    let cl = &mut st.svs.clients[i as usize];
    cl.gentity = gent;
    (*cl.gentity).s.number = i;
    cl.state = CS_ACTIVE;
    cl.lastPacketTime = time;
    cl.netchan.remoteAddress.type_ = NA_BOT;
    cl.rate = 16384;

    i
}

pub unsafe fn SV_BotFreeClient(clientNum: c_int) -> ComResult<()> {
    if clientNum < 0 || clientNum >= sv_maxclients.get().integer() {
        return com_err!(ERR_DROP as c_int, c!("SV_BotFreeClient: bad clientNum: %i"), clientNum);
    }
    let cl = &mut state().svs.clients[clientNum as usize];
    cl.state = CS_FREE;
    cl.name[0] = 0;
    if !cl.gentity.is_null() {
        (*cl.gentity).r.svFlags &= !SVF_BOT;
    }
    Ok(())
}

/// BotDrawDebugPolygons' static cvars.
pub(crate) static BotDrawDebugPolygons_cvars: [CvarCell; 4] = [const { CvarCell::new() }; 4];

pub unsafe fn BotDrawDebugPolygons(
    drawPoly: Option<unsafe extern "C-unwind" fn(color: c_int, numPoints: c_int, points: *mut f32)>,
    _value: c_int,
) -> ComResult<()> {
    let [bot_debug, bot_groundonly, bot_reachability, bot_highlightarea] = &BotDrawDebugPolygons_cvars;

    if BOT.get().debugpolygons.is_none() {
        return Ok(());
    }
    //bot debugging
    if bot_debug.try_get().is_none() {
        bot_debug.set(CvarRef::from_ptr(Cvar_Get(c!("bot_debug"), c!("0"), 0)?));
    }
    //
    if BOT.get().bot_enable != 0 && bot_debug.get().integer() != 0 {
        //show reachabilities
        if bot_reachability.try_get().is_none() {
            bot_reachability.set(CvarRef::from_ptr(Cvar_Get(c!("bot_reachability"), c!("0"), 0)?));
        }
        //show ground faces only
        if bot_groundonly.try_get().is_none() {
            bot_groundonly.set(CvarRef::from_ptr(Cvar_Get(c!("bot_groundonly"), c!("1"), 0)?));
        }
        //get the hightlight area
        if bot_highlightarea.try_get().is_none() {
            bot_highlightarea.set(CvarRef::from_ptr(Cvar_Get(c!("bot_highlightarea"), c!("0"), 0)?));
        }
        //
        let client0 = &state().svs.clients[0];
        let (buttons, gent) = (client0.lastUsercmd.buttons, client0.gentity);
        let mut parm0 = 0;
        if buttons & BUTTON_ATTACK != 0 {
            parm0 |= 1;
        }
        if bot_reachability.get().integer() != 0 {
            parm0 |= 2;
        }
        if bot_groundonly.get().integer() != 0 {
            parm0 |= 4;
        }
        botlib()
            .BotLibVarSet(c!("bot_highlightarea") as *mut c_char, bot_highlightarea.get().string_ptr() as *mut c_char);
        if !gent.is_null() {
            botlib().Test(
                parm0,
                null_mut(),
                (*gent).r.currentOrigin.as_mut_ptr(),
                (*gent).r.currentAngles.as_mut_ptr(),
            );
        }
    } //end if
      //draw all debug polys
    for poly in BOT.get().debugpolygons.iter_mut().flatten() {
        if poly.inuse == 0 {
            continue;
        }
        (drawPoly.unwrap())(poly.color, poly.numPoints, poly.points.as_mut_ptr() as *mut f32);
        //Com_Printf("poly %i, numpoints = %d\n", i, poly->numPoints);
    }
    Ok(())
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

pub(crate) unsafe fn BotImport_Trace(
    bsptrace: *mut bsp_trace_t,
    start: *mut f32,
    mins: *mut f32,
    maxs: *mut f32,
    end: *mut f32,
    passent: c_int,
    contentmask: c_int,
) -> ComResult<()> {
    let mut tr: trace_t = std::mem::zeroed();

    trace(state(), &mut tr, start, mins, maxs, end, passent, contentmask, 0)?;
    copy_trace(bsptrace, &tr);
    Ok(())
}

pub(crate) unsafe fn BotImport_EntityTrace(
    bsptrace: *mut bsp_trace_t,
    start: *mut f32,
    mins: *mut f32,
    maxs: *mut f32,
    end: *mut f32,
    entnum: c_int,
    contentmask: c_int,
) -> ComResult<()> {
    let mut trace: trace_t = std::mem::zeroed();

    SV_ClipToEntity(state(), &mut trace, start, mins, maxs, end, entnum, contentmask, 0)?;
    copy_trace(bsptrace, &trace);
    Ok(())
}

pub(crate) unsafe fn BotImport_PointContents(point: *mut f32) -> ComResult<c_int> {
    Ok(point_contents(state(), point, -1)?)
}

pub(crate) unsafe fn BotImport_inPVS(p1: *mut f32, p2: *mut f32) -> ComResult<c_int> {
    Ok(SV_inPVS(p1, p2)?)
}

pub(crate) unsafe fn BotImport_BSPEntityData() -> *mut c_char {
    CM_EntityString()
}

pub(crate) unsafe fn BotImport_BSPModelMinsMaxsOrigin(
    modelnum: c_int,
    angles: *mut f32,
    outmins: *mut f32,
    outmaxs: *mut f32,
    origin: *mut f32,
) -> ComResult<()> {
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];

    let h = CM_InlineModel(modelnum)?;
    CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr())?;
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
    Ok(())
}

pub(crate) unsafe fn BotImport_GetMemory(size: c_int) -> ComResult<*mut c_void> {
    Ok(Z_TagMalloc(size, TAG_BOTLIB as c_int)?)
}

pub(crate) unsafe fn BotImport_FreeMemory(ptr: *mut c_void) -> ComResult<()> {
    Z_Free(ptr)?;
    Ok(())
}

pub(crate) unsafe fn BotImport_HunkAlloc(size: c_int) -> ComResult<*mut c_void> {
    if Hunk_CheckMark() != 0 {
        return com_err!(ERR_DROP as c_int, c!("SV_Bot_HunkAlloc: Alloc with marks already set\n"));
    }
    Ok(Hunk_Alloc(size, h_high)?)
}

pub(crate) unsafe fn BotImport_DebugPolygonCreate(color: c_int, numPoints: c_int, points: *mut vec3_t) -> c_int {
    let Some(polys) = &mut BOT.get().debugpolygons else {
        return 0;
    };

    let Some(i) = (1..polys.len()).find(|&i| polys[i].inuse == 0) else {
        return 0;
    };
    if !(0..=128).contains(&numPoints) {
        return 0; // the C overruns points[128]: see the module doc
    }
    let poly = &mut polys[i];
    poly.inuse = 1;
    poly.color = color;
    poly.numPoints = numPoints;
    std::ptr::copy_nonoverlapping(points as *const vec3_t, poly.points.as_mut_ptr(), numPoints as usize);
    //
    i as c_int
}

pub unsafe fn BotImport_DebugPolygonShow(id: c_int, color: c_int, numPoints: c_int, points: *mut vec3_t) {
    let Some(polys) = &mut BOT.get().debugpolygons else {
        return;
    };
    if id < 0 || id as usize >= polys.len() || !(0..=128).contains(&numPoints) {
        return; // see the module doc
    }
    let poly = &mut polys[id as usize];
    poly.inuse = 1;
    poly.color = color;
    poly.numPoints = numPoints;
    std::ptr::copy_nonoverlapping(points as *const vec3_t, poly.points.as_mut_ptr(), numPoints as usize);
}

pub(crate) unsafe fn BotImport_DebugPolygonDelete(id: c_int) {
    let Some(polys) = &mut BOT.get().debugpolygons else {
        return;
    };
    if id < 0 || id as usize >= polys.len() {
        return; // see the module doc
    }
    polys[id as usize].inuse = 0;
}

pub(crate) unsafe fn BotImport_DebugLineCreate() -> c_int {
    let mut points: [vec3_t; 1] = [[0.0; 3]; 1];
    BotImport_DebugPolygonCreate(0, 0, points.as_mut_ptr())
}

pub(crate) unsafe fn BotImport_DebugLineDelete(line: c_int) {
    BotImport_DebugPolygonDelete(line);
}

pub(crate) unsafe fn BotImport_DebugLineShow(line: c_int, start: *mut f32, end: *mut f32, color: c_int) {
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

pub(crate) unsafe fn BotClientCommand(client: c_int, command: *mut c_char) -> ComResult<()> {
    if client < 0 || client >= sv_maxclients.get().integer() {
        return Ok(()); // see the module doc
    }
    SV_ExecuteClientCommand(client as usize, command, 1)?;
    Ok(())
}

pub(crate) unsafe fn SV_BotFrame(time: c_int) -> ComResult<()> {
    if BOT.get().bot_enable == 0 {
        return Ok(());
    }
    //NOTE: maybe the game is already shutdown
    let gvm = state().gvm;
    if gvm.is_null() {
        return Ok(());
    }
    vm_call(gvm, BOTAI_START_FRAME as c_int, &[time])?;
    Ok(())
}

pub(crate) unsafe fn SV_BotLibSetup() -> c_int {
    if BOT.get().bot_enable == 0 {
        return 0;
    }

    if BOTLIB.get().is_none() {
        com_printf!(c!("^1Error: SV_BotLibSetup without SV_BotInitBotLib\n"));
        return -1;
    }

    botlib().BotLibSetup()
}

/// Called when either the entire server is being killed, or
/// it is changing to a different game directory.
pub(crate) unsafe fn SV_BotLibShutdown() -> c_int {
    if BOTLIB.get().is_none() {
        return -1;
    }

    botlib().BotLibShutdown()
}

pub(crate) unsafe fn SV_BotInitCvars() -> ComResult<()> {
    Cvar_Get(c!("bot_enable"), c!("1"), 0)?; //enable the bot
    Cvar_Get(c!("bot_developer"), c!("0"), CVAR_CHEAT)?; //bot developer mode
    Cvar_Get(c!("bot_debug"), c!("0"), CVAR_CHEAT)?; //enable bot debugging
    Cvar_Get(c!("bot_maxdebugpolys"), c!("2"), 0)?; //maximum number of debug polys
    Cvar_Get(c!("bot_groundonly"), c!("1"), 0)?; //only show ground faces of areas
    Cvar_Get(c!("bot_reachability"), c!("0"), 0)?; //show all reachabilities to other areas
    Cvar_Get(c!("bot_visualizejumppads"), c!("0"), CVAR_CHEAT)?; //show jumppads
    Cvar_Get(c!("bot_saveroutingcache"), c!("0"), 0)?; //save routing cache
    Cvar_Get(c!("bot_thinktime"), c!("100"), CVAR_CHEAT)?; //msec the bots thinks
    Cvar_Get(c!("bot_reloadcharacters"), c!("0"), 0)?; //reload the bot characters each time
    Cvar_Get(c!("bot_testichat"), c!("0"), 0)?; //test ichats
    Cvar_Get(c!("bot_testrchat"), c!("0"), 0)?; //test rchats
    Cvar_Get(c!("bot_testsolid"), c!("0"), CVAR_CHEAT)?; //test for solid areas
    Cvar_Get(c!("bot_testclusters"), c!("0"), CVAR_CHEAT)?; //test the AAS clusters
    Cvar_Get(c!("bot_fastchat"), c!("0"), 0)?; //fast chatting bots
    Cvar_Get(c!("bot_nochat"), c!("0"), 0)?; //disable chats
    Cvar_Get(c!("bot_pause"), c!("0"), CVAR_CHEAT)?; //pause the bots thinking
    Cvar_Get(c!("bot_report"), c!("0"), CVAR_CHEAT)?; //get a full report in ctf
    Cvar_Get(c!("bot_grapple"), c!("0"), 0)?; //enable grapple
    Cvar_Get(c!("bot_rocketjump"), c!("1"), 0)?; //enable rocket jumping
    Cvar_Get(c!("bot_challenge"), c!("0"), 0)?; //challenging bot
    Cvar_Get(c!("bot_minplayers"), c!("0"), 0)?; //minimum players in a team or the game
    Cvar_Get(c!("bot_interbreedchar"), c!(""), CVAR_CHEAT)?; //bot character used for interbreeding
    Cvar_Get(c!("bot_interbreedbots"), c!("10"), CVAR_CHEAT)?; //number of bots used for interbreeding
    Cvar_Get(c!("bot_interbreedcycle"), c!("20"), CVAR_CHEAT)?; //bot interbreeding cycle
    Cvar_Get(c!("bot_interbreedwrite"), c!(""), CVAR_CHEAT)?; //write interbreeded bots to this file
    Ok(())
}

/// The botlib's imports: SV_BotInitBotLib's `botlib_import` table.
pub struct SvBotImport;

pub static SV_BOT_IMPORT: SvBotImport = SvBotImport;

impl BotImport for SvBotImport {
    /// BotImport_Print, of the text the botlib formatted
    unsafe fn Print(&self, type_: c_int, text: &CStr) {
        let str = text.as_ptr();
        match type_ {
            PRT_MESSAGE => {
                com_printf!(c!("%s"), str);
            }
            PRT_WARNING => {
                com_printf!(c!("^3Warning: %s"), str);
            }
            PRT_ERROR => {
                com_printf!(c!("^1Error: %s"), str);
            }
            PRT_FATAL => {
                com_printf!(c!("^1Fatal: %s"), str);
            }
            PRT_EXIT => {
                com_error!(ERR_DROP as c_int, c!("^1Exit: %s"), str);
            }
            _ => {
                com_printf!(c!("unknown print type\n"));
            }
        }
    }
    /// what the C botlib calls by name
    unsafe fn Error(&self, text: &CStr) -> ! {
        com_error!(ERR_FATAL as c_int, c!("%s"), text.as_ptr())
    }
    unsafe fn Trace(
        &self,
        trace: *mut bsp_trace_t,
        start: *mut vec_t,
        mins: *mut vec_t,
        maxs: *mut vec_t,
        end: *mut vec_t,
        passent: c_int,
        contentmask: c_int,
    ) {
        BotImport_Trace(trace, start, mins, maxs, end, passent, contentmask).or_raise()
    }
    unsafe fn EntityTrace(
        &self,
        trace: *mut bsp_trace_t,
        start: *mut vec_t,
        mins: *mut vec_t,
        maxs: *mut vec_t,
        end: *mut vec_t,
        entnum: c_int,
        contentmask: c_int,
    ) {
        BotImport_EntityTrace(trace, start, mins, maxs, end, entnum, contentmask).or_raise()
    }
    unsafe fn PointContents(&self, point: *mut vec_t) -> c_int {
        BotImport_PointContents(point).or_raise()
    }
    unsafe fn inPVS(&self, p1: *mut vec_t, p2: *mut vec_t) -> c_int {
        BotImport_inPVS(p1, p2).or_raise()
    }
    unsafe fn BSPEntityData(&self) -> *mut c_char {
        BotImport_BSPEntityData()
    }
    unsafe fn BSPModelMinsMaxsOrigin(
        &self,
        modelnum: c_int,
        angles: *mut vec_t,
        mins: *mut vec_t,
        maxs: *mut vec_t,
        origin: *mut vec_t,
    ) {
        BotImport_BSPModelMinsMaxsOrigin(modelnum, angles, mins, maxs, origin).or_raise()
    }
    unsafe fn BotClientCommand(&self, client: c_int, command: *mut c_char) {
        // botlib cannot take the error: raised
        BotClientCommand(client, command).or_raise()
    }

    //memory management
    unsafe fn GetMemory(&self, size: c_int) -> *mut c_void {
        BotImport_GetMemory(size).or_raise()
    }
    unsafe fn FreeMemory(&self, ptr: *mut c_void) {
        BotImport_FreeMemory(ptr).or_raise()
    }
    unsafe fn AvailableMemory(&self) -> c_int {
        Z_AvailableMemory()
    }
    unsafe fn HunkAlloc(&self, size: c_int) -> *mut c_void {
        BotImport_HunkAlloc(size).or_raise()
    }

    // file system access
    unsafe fn FS_FOpenFile(&self, qpath: *const c_char, file: *mut fileHandle_t, mode: fsMode_t) -> c_int {
        FS_FOpenFileByMode(qpath, file, mode).or_raise()
    }
    unsafe fn FS_Read(&self, buffer: *mut c_void, len: c_int, f: fileHandle_t) -> c_int {
        FS_Read2(buffer, len, f).or_raise()
    }
    unsafe fn FS_Write(&self, buffer: *const c_void, len: c_int, f: fileHandle_t) -> c_int {
        FS_Write(buffer, len, f).or_raise()
    }
    unsafe fn FS_FCloseFile(&self, f: fileHandle_t) {
        FS_FCloseFile(f).or_raise()
    }
    unsafe fn FS_Seek(&self, f: fileHandle_t, offset: c_long, origin: c_int) -> c_int {
        FS_Seek(f, offset, origin).or_raise()
    }

    //debug lines
    unsafe fn DebugLineCreate(&self) -> c_int {
        BotImport_DebugLineCreate()
    }
    unsafe fn DebugLineDelete(&self, line: c_int) {
        BotImport_DebugLineDelete(line)
    }
    unsafe fn DebugLineShow(&self, line: c_int, start: *mut vec_t, end: *mut vec_t, color: c_int) {
        BotImport_DebugLineShow(line, start, end, color)
    }

    //debug polygons
    unsafe fn DebugPolygonCreate(&self, color: c_int, numPoints: c_int, points: *mut vec3_t) -> c_int {
        BotImport_DebugPolygonCreate(color, numPoints, points)
    }
    unsafe fn DebugPolygonDelete(&self, id: c_int) {
        BotImport_DebugPolygonDelete(id)
    }
}

pub(crate) unsafe fn SV_BotInitBotLib() {
    // (Z_Malloc'd in the C: zeroed)
    let n = Cvar_VariableIntegerValue(c!("bot_maxdebugpolys")).max(0) as usize;
    BOT.get().debugpolygons = Some(vec![std::mem::zeroed(); n]);

    let export = q3botlib::be_interface::GetBotLibAPI(BOTLIB_API_VERSION, &SV_BOT_IMPORT);
    *BOTLIB.get() = export;
    if cfg!(debug_assertions) && export.is_none() {
        // assert(botlib_export); 	// bk001129 - somehow we end up with a zero import.
        std::process::abort();
    }
}

//
//  * * * BOT AI CODE IS BELOW THIS POINT * * *
//

pub unsafe fn SV_BotGetConsoleMessage(client: c_int, buf: *mut c_char, size: c_int) -> c_int {
    if client < 0 || client >= sv_maxclients.get().integer() {
        return 0; // see the module doc
    }
    let st = state();
    let time = st.svs.time;
    let cl = &mut st.svs.clients[client as usize];
    cl.lastPacketTime = time;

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

pub unsafe fn SV_BotGetSnapshotEntity(client: c_int, sequence: c_int) -> c_int {
    if client < 0 || client >= sv_maxclients.get().integer() {
        return -1; // see the module doc
    }
    let svs = &state().svs;
    let cl = &svs.clients[client as usize];
    let frame = &cl.frames[(cl.netchan.outgoingSequence & PACKET_MASK) as usize];
    if sequence < 0 || sequence >= frame.num_entities {
        return -1;
    }
    svs.snapshot_entity(frame.first_entity.wrapping_add(sequence)).number
}
