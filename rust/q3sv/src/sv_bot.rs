//! sv_bot.c: the server side of the bots: bot client slots, the botlib's
//! imports (`BotImport_*`: print, traces, files, debug polygons;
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

use q3shared::{c, com_err};
use q3shared::error::{ComResult, OrRaise};
use q3core::cstr_raw::cstr;
use std::ffi::{c_char, c_int, c_long, CStr, CString};

use q3shared::global::Global;

use q3botlib::be_interface::BotImport;
use qcommon::host::DrawPoly;
use q3shared::cvar::CvarCell;
use q3shared::q_math::{RadiusFromBounds, VectorNormalize};
use q3shared::q_shared::Q_strncpyz;
use qcommon::cm::load::{CM_EntityString, CM_InlineModel, CM_ModelBounds};
use qcommon::cvar::{Cvar_Get, Cvar_VariableIntegerValue};
use qcommon::files::{FS_FCloseFile, FS_FOpenFileByMode, FS_Read, FS_Seek, FS_Write};
use qcommon::net_chan::NA_BOT;

use crate::state::{enter, park, ServerState};
use crate::sv_client::SV_ExecuteClientCommand;
use crate::sv_game::{botlib, game_bot_ai_start_frame, SV_inPVS, BOTLIB};
use crate::sv_main::*;
use crate::sv_world::{SV_ClipToEntity, SV_PointContents, SV_Trace};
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

pub fn SV_BotAllocateClient(sv: &mut ServerState) -> c_int {
    // find a client slot
    let mut i = 0;
    while i < sv_maxclients.get().integer() {
        if sv.svs.clients[i as usize].state == CS_FREE {
            break;
        }
        i += 1;
    }

    if i == sv_maxclients.get().integer() {
        return -1;
    }

    let time = sv.svs.time;
    sv.edit_gentity(i, |e| e.s.number = i);
    let cl = &mut sv.svs.clients[i as usize];
    cl.gentity = Some(i as usize);
    cl.state = CS_ACTIVE;
    cl.lastPacketTime = time;
    cl.netchan.remoteAddress.type_ = NA_BOT;
    cl.rate = 16384;

    i
}

pub fn SV_BotFreeClient(sv: &mut ServerState, clientNum: c_int) -> ComResult<()> {
    if clientNum < 0 || clientNum >= sv_maxclients.get().integer() {
        return com_err!(ERR_DROP as c_int, c!("SV_BotFreeClient: bad clientNum: %i"), clientNum);
    }
    let cl = &mut sv.svs.clients[clientNum as usize];
    cl.state = CS_FREE;
    cl.name[0] = 0;
    if let Some(g) = cl.gentity {
        sv.edit_gentity(g as c_int, |e| e.r.svFlags &= !SVF_BOT);
    }
    Ok(())
}

/// BotDrawDebugPolygons' static cvars.
pub(crate) static BotDrawDebugPolygons_cvars: [CvarCell; 4] = [const { CvarCell::new() }; 4];

pub fn BotDrawDebugPolygons(sv: &mut ServerState, draw_poly: Option<DrawPoly<'_>>, _value: c_int) -> ComResult<()> {
    let [bot_debug, bot_groundonly, bot_reachability, bot_highlightarea] = &BotDrawDebugPolygons_cvars;

    if BOT.enter().debugpolygons.is_none() {
        return Ok(());
    }
    //bot debugging
    if bot_debug.try_get().is_none() {
        bot_debug.set(Some(Cvar_Get(c"bot_debug", c"0", 0)?));
    }
    //
    let bot_enable = BOT.enter().bot_enable;
    if bot_enable != 0 && bot_debug.get().integer() != 0 {
        //show reachabilities
        if bot_reachability.try_get().is_none() {
            bot_reachability.set(Some(Cvar_Get(c"bot_reachability", c"0", 0)?));
        }
        //show ground faces only
        if bot_groundonly.try_get().is_none() {
            bot_groundonly.set(Some(Cvar_Get(c"bot_groundonly", c"1", 0)?));
        }
        //get the hightlight area
        if bot_highlightarea.try_get().is_none() {
            bot_highlightarea.set(Some(Cvar_Get(c"bot_highlightarea", c"0", 0)?));
        }
        //
        let client0 = &sv.svs.clients[0];
        let (buttons, gent) = (client0.lastUsercmd.buttons, client0.gentity.map(|g| sv.gentity(g as c_int)));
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
        let highlight = bot_highlightarea.get().string();
        park(sv, || {
            botlib().BotLibVarSet(c"bot_highlightarea", &highlight);
            if let Some(mut gent) = gent {
                botlib().Test(parm0, c"", &mut gent.r.currentOrigin, &mut gent.r.currentAngles);
            }
        });
    } //end if
      //draw all debug polys
    if let Some(draw_poly) = draw_poly {
        let n = BOT.enter().debugpolygons.as_ref().map_or(0, |p| p.len());
        for i in 0..n {
            // a copy: the callback must not run under the state's guard
            let poly = BOT.enter().debugpolygons.as_ref().map(|p| p[i]);
            let Some(poly) = poly else { break };
            if poly.inuse == 0 {
                continue;
            }
            draw_poly(poly.color, &poly.points[..poly.numPoints as usize]);
            //Com_Printf("poly %i, numpoints = %d\n", i, poly->numPoints);
        }
    } else if BOT.enter().debugpolygons.as_ref().is_some_and(|p| p.iter().any(|p| p.inuse != 0)) {
        // the C calls a NULL drawPoly here
        std::process::abort();
    }
    Ok(())
}

/// Copies a trace_t into the botlib's bsp_trace_t, as both BotImport
/// traces do.
fn copy_trace(b: &mut bsp_trace_t, trace: &trace_t) {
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

pub(crate) fn BotImport_BSPModelMinsMaxsOrigin(
    modelnum: c_int,
    angles: &vec3_t,
    outmins: &mut vec3_t,
    outmaxs: &mut vec3_t,
    origin: Option<&mut vec3_t>,
) -> ComResult<()> {
    let h = CM_InlineModel(modelnum)?;
    let (mut mins, mut maxs) = CM_ModelBounds(h)?;
    //if the model is rotated
    if angles[0] != 0.0 || angles[1] != 0.0 || angles[2] != 0.0 {
        // expand for rotation

        let max = RadiusFromBounds(&mins, &maxs);
        for i in 0..3 {
            mins[i] = -max;
            maxs[i] = max;
        }
    }
    *outmins = mins;
    *outmaxs = maxs;
    if let Some(origin) = origin {
        *origin = [0.0; 3];
    }
    Ok(())
}

pub(crate) fn BotImport_DebugPolygonCreate(color: c_int, points: &[vec3_t]) -> c_int {
    let mut bot = BOT.enter();
    let Some(polys) = &mut bot.debugpolygons else {
        return 0;
    };

    let Some(i) = (1..polys.len()).find(|&i| polys[i].inuse == 0) else {
        return 0;
    };
    if points.len() > 128 {
        return 0; // the C overruns points[128]: see the module doc
    }
    let poly = &mut polys[i];
    poly.inuse = 1;
    poly.color = color;
    poly.numPoints = points.len() as c_int;
    poly.points[..points.len()].copy_from_slice(points);
    //
    i as c_int
}

pub fn BotImport_DebugPolygonShow(id: c_int, color: c_int, points: &[vec3_t]) {
    let mut bot = BOT.enter();
    let Some(polys) = &mut bot.debugpolygons else {
        return;
    };
    if id < 0 || id as usize >= polys.len() || points.len() > 128 {
        return; // see the module doc
    }
    let poly = &mut polys[id as usize];
    poly.inuse = 1;
    poly.color = color;
    poly.numPoints = points.len() as c_int;
    poly.points[..points.len()].copy_from_slice(points);
}

pub(crate) fn BotImport_DebugPolygonDelete(id: c_int) {
    let mut bot = BOT.enter();
    let Some(polys) = &mut bot.debugpolygons else {
        return;
    };
    if id < 0 || id as usize >= polys.len() {
        return; // see the module doc
    }
    polys[id as usize].inuse = 0;
}

pub(crate) fn BotImport_DebugLineCreate() -> c_int {
    BotImport_DebugPolygonCreate(0, &[])
}

pub(crate) fn BotImport_DebugLineDelete(line: c_int) {
    BotImport_DebugPolygonDelete(line);
}

pub(crate) fn BotImport_DebugLineShow(line: c_int, start: &vec3_t, end: &vec3_t, color: c_int) {
    let mut points: [vec3_t; 4] = [[0.0; 3]; 4];
    let mut dir: vec3_t = [0.0; 3];
    let mut cross: vec3_t = [0.0; 3];
    let up: vec3_t = [0.0, 0.0, 1.0];

    points[0] = *start;
    points[1] = *start;
    //points[1][2] -= 2;
    points[2] = *end;
    //points[2][2] -= 2;
    points[3] = *end;

    for k in 0..3 {
        dir[k] = end[k] - start[k];
    }
    VectorNormalize(&mut dir);
    let dot = dir[0] * up[0] + dir[1] * up[1] + dir[2] * up[2];
    if dot as f64 > 0.99 || (dot as f64) < -0.99 {
        cross = [1.0, 0.0, 0.0];
    } else {
        cross[0] = dir[1] * up[2] - dir[2] * up[1];
        cross[1] = dir[2] * up[0] - dir[0] * up[2];
        cross[2] = dir[0] * up[1] - dir[1] * up[0];
    }

    VectorNormalize(&mut cross);

    let ma = |p: &mut vec3_t, s: f32| {
        for k in 0..3 {
            p[k] += cross[k] * s;
        }
    };
    ma(&mut points[0], 2.0);
    ma(&mut points[1], -2.0);
    ma(&mut points[2], -2.0);
    ma(&mut points[3], 2.0);

    BotImport_DebugPolygonShow(line, color, &points);
}

pub(crate) fn BotClientCommand(sv: &mut ServerState, client: c_int, command: &CStr) -> ComResult<()> {
    if client < 0 || client >= sv_maxclients.get().integer() {
        return Ok(()); // see the module doc
    }
    SV_ExecuteClientCommand(sv, client as usize, command, 1)?;
    Ok(())
}

pub(crate) fn SV_BotFrame(sv: &mut ServerState, time: c_int) -> ComResult<()> {
    if BOT.enter().bot_enable == 0 {
        return Ok(());
    }
    //NOTE: maybe the game is already shutdown
    if sv.gvm.is_none() {
        return Ok(());
    }
    game_bot_ai_start_frame(sv, time)?;
    Ok(())
}

/// (Called with the server's state not held: the botlib calls its imports.)
pub(crate) fn SV_BotLibSetup() -> c_int {
    if BOT.enter().bot_enable == 0 {
        return 0;
    }

    if BOTLIB.enter().is_none() {
        com_printf!(c!("^1Error: SV_BotLibSetup without SV_BotInitBotLib\n"));
        return -1;
    }

    botlib().BotLibSetup()
}

/// Called when either the entire server is being killed, or
/// it is changing to a different game directory.
pub(crate) fn SV_BotLibShutdown() -> c_int {
    if BOTLIB.enter().is_none() {
        return -1;
    }

    botlib().BotLibShutdown()
}

pub(crate) fn SV_BotInitCvars() -> ComResult<()> {
    Cvar_Get(c"bot_enable", c"1", 0)?; //enable the bot
    Cvar_Get(c"bot_developer", c"0", CVAR_CHEAT)?; //bot developer mode
    Cvar_Get(c"bot_debug", c"0", CVAR_CHEAT)?; //enable bot debugging
    Cvar_Get(c"bot_maxdebugpolys", c"2", 0)?; //maximum number of debug polys
    Cvar_Get(c"bot_groundonly", c"1", 0)?; //only show ground faces of areas
    Cvar_Get(c"bot_reachability", c"0", 0)?; //show all reachabilities to other areas
    Cvar_Get(c"bot_visualizejumppads", c"0", CVAR_CHEAT)?; //show jumppads
    Cvar_Get(c"bot_saveroutingcache", c"0", 0)?; //save routing cache
    Cvar_Get(c"bot_thinktime", c"100", CVAR_CHEAT)?; //msec the bots thinks
    Cvar_Get(c"bot_reloadcharacters", c"0", 0)?; //reload the bot characters each time
    Cvar_Get(c"bot_testichat", c"0", 0)?; //test ichats
    Cvar_Get(c"bot_testrchat", c"0", 0)?; //test rchats
    Cvar_Get(c"bot_testsolid", c"0", CVAR_CHEAT)?; //test for solid areas
    Cvar_Get(c"bot_testclusters", c"0", CVAR_CHEAT)?; //test the AAS clusters
    Cvar_Get(c"bot_fastchat", c"0", 0)?; //fast chatting bots
    Cvar_Get(c"bot_nochat", c"0", 0)?; //disable chats
    Cvar_Get(c"bot_pause", c"0", CVAR_CHEAT)?; //pause the bots thinking
    Cvar_Get(c"bot_report", c"0", CVAR_CHEAT)?; //get a full report in ctf
    Cvar_Get(c"bot_grapple", c"0", 0)?; //enable grapple
    Cvar_Get(c"bot_rocketjump", c"1", 0)?; //enable rocket jumping
    Cvar_Get(c"bot_challenge", c"0", 0)?; //challenging bot
    Cvar_Get(c"bot_minplayers", c"0", 0)?; //minimum players in a team or the game
    Cvar_Get(c"bot_interbreedchar", c"", CVAR_CHEAT)?; //bot character used for interbreeding
    Cvar_Get(c"bot_interbreedbots", c"10", CVAR_CHEAT)?; //number of bots used for interbreeding
    Cvar_Get(c"bot_interbreedcycle", c"20", CVAR_CHEAT)?; //bot interbreeding cycle
    Cvar_Get(c"bot_interbreedwrite", c"", CVAR_CHEAT)?; //write interbreeded bots to this file
    Ok(())
}

/// The botlib's imports: SV_BotInitBotLib's `botlib_import` table.
pub struct SvBotImport;

pub static SV_BOT_IMPORT: SvBotImport = SvBotImport;

impl BotImport for SvBotImport {
    /// BotImport_Print, of the text the botlib formatted
    fn Print(&self, type_: c_int, text: &CStr) {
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
    fn Error(&self, text: &CStr) -> ! {
        com_error!(ERR_FATAL as c_int, c!("%s"), text.as_ptr())
    }
    fn Trace(
        &self,
        bsptrace: &mut bsp_trace_t,
        start: &vec3_t,
        mins: &vec3_t,
        maxs: &vec3_t,
        end: &vec3_t,
        passent: c_int,
        contentmask: c_int,
    ) {
        let tr = SV_Trace(&enter(), start, Some(mins), Some(maxs), end, passent, contentmask, 0).or_raise();
        copy_trace(bsptrace, &tr);
    }
    fn EntityTrace(
        &self,
        bsptrace: &mut bsp_trace_t,
        start: &vec3_t,
        mins: &vec3_t,
        maxs: &vec3_t,
        end: &vec3_t,
        entnum: c_int,
        contentmask: c_int,
    ) {
        let tr = SV_ClipToEntity(&enter(), start, mins, maxs, end, entnum, contentmask, 0).or_raise();
        copy_trace(bsptrace, &tr);
    }
    fn PointContents(&self, point: &vec3_t) -> c_int {
        SV_PointContents(&enter(), point, -1).or_raise()
    }
    fn inPVS(&self, p1: &vec3_t, p2: &vec3_t) -> c_int {
        SV_inPVS(p1, p2).or_raise()
    }
    fn BSPEntityData(&self) -> CString {
        CM_EntityString()
    }
    fn BSPModelMinsMaxsOrigin(
        &self,
        modelnum: c_int,
        angles: &vec3_t,
        mins: &mut vec3_t,
        maxs: &mut vec3_t,
        origin: Option<&mut vec3_t>,
    ) {
        BotImport_BSPModelMinsMaxsOrigin(modelnum, angles, mins, maxs, origin).or_raise()
    }
    fn BotClientCommand(&self, client: c_int, command: &CStr) {
        // botlib cannot take the error: raised
        BotClientCommand(&mut enter(), client, command).or_raise()
    }

    // file system access
    fn FS_FOpenFile(&self, qpath: &CStr, file: &mut fileHandle_t, mode: fsMode_t) -> c_int {
        let (len, f) = FS_FOpenFileByMode(qpath, mode).or_raise();
        *file = f;
        len
    }
    fn FS_Read(&self, buffer: &mut [u8], f: fileHandle_t) -> c_int {
        FS_Read(buffer, f).or_raise()
    }
    fn FS_Write(&self, buffer: &[u8], f: fileHandle_t) -> c_int {
        FS_Write(buffer, f).or_raise()
    }
    fn FS_FCloseFile(&self, f: fileHandle_t) {
        FS_FCloseFile(f).or_raise()
    }
    fn FS_Seek(&self, f: fileHandle_t, offset: c_long, origin: c_int) -> c_int {
        FS_Seek(f, offset, origin).or_raise()
    }

    //debug lines
    fn DebugLineCreate(&self) -> c_int {
        BotImport_DebugLineCreate()
    }
    fn DebugLineDelete(&self, line: c_int) {
        BotImport_DebugLineDelete(line)
    }
    fn DebugLineShow(&self, line: c_int, start: &vec3_t, end: &vec3_t, color: c_int) {
        BotImport_DebugLineShow(line, start, end, color)
    }

    //debug polygons
    fn DebugPolygonCreate(&self, color: c_int, points: &[vec3_t]) -> c_int {
        BotImport_DebugPolygonCreate(color, points)
    }
    fn DebugPolygonDelete(&self, id: c_int) {
        BotImport_DebugPolygonDelete(id)
    }
}

pub(crate) fn SV_BotInitBotLib() {
    // (Z_Malloc'd in the C: zeroed)
    let n = Cvar_VariableIntegerValue(c"bot_maxdebugpolys").max(0) as usize;
    let zero = bot_debugpoly_t { inuse: 0, color: 0, numPoints: 0, points: [[0.0; 3]; 128] };
    BOT.enter().debugpolygons = Some(vec![zero; n]);

    let export = q3botlib::be_interface::GetBotLibAPI(BOTLIB_API_VERSION, &SV_BOT_IMPORT);
    *BOTLIB.enter() = export;
    if cfg!(debug_assertions) && export.is_none() {
        // assert(botlib_export); 	// bk001129 - somehow we end up with a zero import.
        std::process::abort();
    }
}

//
//  * * * BOT AI CODE IS BELOW THIS POINT * * *
//

pub fn SV_BotGetConsoleMessage(sv: &mut ServerState, client: c_int, buf: &mut [c_char]) -> c_int {
    if client < 0 || client >= sv_maxclients.get().integer() {
        return 0; // see the module doc
    }
    let time = sv.svs.time;
    let cl = &mut sv.svs.clients[client as usize];
    cl.lastPacketTime = time;

    if cl.reliableAcknowledge == cl.reliableSequence {
        return 0;
    }

    cl.reliableAcknowledge = cl.reliableAcknowledge.wrapping_add(1);
    let index = (cl.reliableAcknowledge & (MAX_RELIABLE_COMMANDS - 1)) as usize;

    if cl.reliableCommands[index][0] == 0 {
        return 0;
    }

    Q_strncpyz(buf, cstr(&cl.reliableCommands[index]));
    1
}

pub fn SV_BotGetSnapshotEntity(sv: &ServerState, client: c_int, sequence: c_int) -> c_int {
    if client < 0 || client >= sv_maxclients.get().integer() {
        return -1; // see the module doc
    }
    let svs = &sv.svs;
    let cl = &svs.clients[client as usize];
    let frame = &cl.frames[(cl.netchan.outgoingSequence & PACKET_MASK) as usize];
    if sequence < 0 || sequence >= frame.num_entities {
        return -1;
    }
    svs.snapshot_entity(frame.first_entity.wrapping_add(sequence)).number
}
