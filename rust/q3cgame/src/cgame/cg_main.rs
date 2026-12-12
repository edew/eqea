//! cg_main.c: initialization and primary entry point for cgame: vmMain,
//! the globals and cvars, media registration, and (missionpack) the HUD
//! menus' display context.
//!
//! The variadic functions are defined with `q3shared::variadic!` in the
//! private module `def`; Rust code calls them through the `extern "C"`
//! declarations below.
//!
//! Found in the C:
//! - CG_Printf, CG_Error, Com_Error and Com_Printf vsprintf into a
//!   1024-byte buffer, which a longer message overruns (a server command
//!   can be 1023 characters, and "Unknown client game command: %s" adds
//!   to it). Here they format with vsnprintf, so a longer message is cut
//!   to fit.
//! - CG_RegisterSounds and CG_RegisterGraphics strcpy CS_ITEMS into
//!   items[MAX_ITEMS + 1], which a longer configstring overruns, and
//!   CG_RegisterGraphics reads items[] past the string's end where it is
//!   uninitialized. Here the copy is Q_strncpyz's: cut to fit, the rest
//!   zeros.
//! - CG_FeederItemText tests `1 << sp->client` for a client up to 63: the
//!   shift wraps as x86's does (GCC's code), not patched.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::ffi::CString;

// CG_Printf, CG_Error, and q_shared.h's Com_Error and Com_Printf, which
// the module defines for q3bg's bg_*.c (C variadics): the calls are
// macros that format at the call site (cg_printf! ..., in mod.rs) into the
// buffers of the functions below

/// `#ifdef MISSIONPACK a #else b #endif` for an expression
#[cfg(missionpack)]
macro_rules! mp_else {
    ($a:expr, $b:expr) => {
        $a
    };
}
#[cfg(not(missionpack))]
macro_rules! mp_else {
    ($a:expr, $b:expr) => {
        $b
    };
}

/// vmMain: the client's calls into the module (q3shared's CgameExports),
/// each an entry point (Cx::entry).
struct CgameModule;

impl CgameExports for CgameModule {
    fn Init(&self, serverMessageNum: c_int, serverCommandSequence: c_int, clientNum: c_int) {
        let mut cx = enter();
        CG_Init(&mut cx, serverMessageNum, serverCommandSequence, clientNum)
    }
    fn Shutdown(&self) {
        // vmMain took the entry for every command
        let _cx = enter();
        CG_Shutdown()
    }
    fn ConsoleCommand(&self) -> bool {
        let mut cx = enter();
        CG_ConsoleCommand(&mut cx) != 0
    }
    fn DrawActiveFrame(&self, serverTime: c_int, stereoView: stereoFrame_t, demoPlayback: bool) {
        let mut cx = enter();
        CG_DrawActiveFrame(&mut cx, serverTime, stereoView, demoPlayback as qboolean)
    }
    fn CrosshairPlayer(&self) -> c_int {
        let mut cx = enter();
        CG_CrosshairPlayer(&mut cx)
    }
    fn LastAttacker(&self) -> c_int {
        let mut cx = enter();
        CG_LastAttacker(&mut cx)
    }
    fn KeyEvent(&self, key: c_int, down: bool) {
        let mut cx = enter();
        CG_KeyEvent(&mut cx, key, down as qboolean)
    }
    fn MouseEvent(&self, dx: c_int, dy: c_int) {
        let mut cx = enter();
        #[cfg(missionpack)]
        {
            cx.dc_mut().cursorx = cx.cgs.cursorX;
            cx.dc_mut().cursory = cx.cgs.cursorY;
        }
        CG_MouseEvent(&mut cx, dx, dy)
    }
    fn EventHandling(&self, type_: c_int) {
        let mut cx = enter();
        CG_EventHandling(&mut cx, type_)
    }
}

/// How the engine enters the module (q3platform's native_module!)
pub const ENTRY: ModuleEntry =
    ModuleEntry::Cgame { set_imports: super::cg_syscalls::set_imports, exports: &CgameModule };

macro_rules! vm_cvars {
    ($($(#[$m:meta])* $name:ident),* $(,)?) => {
q3zero::zeroable! {
        /// The module's vmCvar_ts, in CgState (cx.cv)
        pub struct CgCvars {
            $(
                $(#[$m])*
                pub $name: vmCvar_t,
            )*
        }
}
    };
}

#[derive(Copy, Clone)]
struct cvarTable_t {
    /// the vmCvar_t in CgCvars
    vmCvar: fn(&mut CgCvars) -> &mut vmCvar_t,
    cvarName: &'static CStr,
    defaultString: &'static CStr,
    cvarFlags: c_int,
}

macro_rules! cv {
    ($v:ident, $name:literal, $def:expr, $flags:expr) => {
        cvarTable_t {
            vmCvar: |c: &mut CgCvars| -> &mut vmCvar_t { &mut c.$v },
            cvarName: $name,
            defaultString: $def,
            cvarFlags: $flags,
        }
    };
}

vm_cvars! {
    cg_railTrailTime,
    cg_centertime,
    cg_runpitch,
    cg_runroll,
    cg_bobup,
    cg_bobpitch,
    cg_bobroll,
    cg_swingSpeed,
    cg_shadows,
    cg_gibs,
    cg_drawTimer,
    cg_drawFPS,
    cg_drawSnapshot,
    cg_draw3dIcons,
    cg_drawIcons,
    cg_drawAmmoWarning,
    cg_drawCrosshair,
    cg_drawCrosshairNames,
    cg_drawRewards,
    cg_crosshairSize,
    cg_crosshairX,
    cg_crosshairY,
    cg_crosshairHealth,
    cg_draw2D,
    cg_drawStatus,
    cg_animSpeed,
    cg_debugAnim,
    cg_debugPosition,
    cg_debugEvents,
    cg_errorDecay,
    cg_nopredict,
    cg_noPlayerAnims,
    cg_showmiss,
    cg_footsteps,
    cg_addMarks,
    cg_brassTime,
    cg_viewsize,
    cg_drawGun,
    cg_gun_frame,
    cg_gun_x,
    cg_gun_y,
    cg_gun_z,
    cg_tracerChance,
    cg_tracerWidth,
    cg_tracerLength,
    cg_autoswitch,
    cg_ignore,
    cg_simpleItems,
    cg_fov,
    cg_zoomFov,
    cg_thirdPerson,
    cg_thirdPersonRange,
    cg_thirdPersonAngle,
    cg_stereoSeparation,
    cg_lagometer,
    cg_drawAttacker,
    cg_synchronousClients,
    cg_teamChatTime,
    cg_teamChatHeight,
    cg_stats,
    cg_buildScript,
    cg_forceModel,
    cg_paused,
    cg_blood,
    cg_predictItems,
    cg_deferPlayers,
    cg_drawTeamOverlay,
    cg_teamOverlayUserinfo,
    cg_drawFriend,
    cg_teamChatsOnly,
    cg_noVoiceChats,
    cg_noVoiceText,
    #[cfg(missionpack)]
    cg_hudFiles,
    cg_scorePlum,
    cg_smoothClients,
    pmove_fixed,
    //vmCvar_t	cg_pmove_fixed;
    pmove_msec,
    cg_cameraMode,
    cg_cameraOrbit,
    cg_cameraOrbitDelay,
    cg_timescaleFadeEnd,
    cg_timescaleFadeSpeed,
    cg_timescale,
    cg_smallFont,
    cg_bigFont,
    cg_noTaunt,
    cg_noProjectileTrail,
    cg_oldRail,
    cg_oldRocket,
    cg_oldPlasma,
    cg_trueLightning,

    #[cfg(missionpack)] cg_redTeamName,
    #[cfg(missionpack)] cg_blueTeamName,
    #[cfg(missionpack)] cg_currentSelectedPlayer,
    #[cfg(missionpack)] cg_currentSelectedPlayerName,
    #[cfg(missionpack)] cg_singlePlayer,
    #[cfg(missionpack)] cg_enableDust,
    #[cfg(missionpack)] cg_enableBreath,
    #[cfg(missionpack)] cg_singlePlayerActive,
    #[cfg(missionpack)] cg_recordSPDemo,
    #[cfg(missionpack)] cg_recordSPDemoName,
    #[cfg(missionpack)] cg_obeliskRespawnDelay,
}

#[cfg(missionpack)]
const CVAR_TABLE_SIZE: usize = 101;
#[cfg(not(missionpack))]
const CVAR_TABLE_SIZE: usize = 89;

const cvarTable: [cvarTable_t; CVAR_TABLE_SIZE] = [
    cv!(cg_ignore, c"cg_ignore", c"0", 0), // used for debugging
    cv!(cg_autoswitch, c"cg_autoswitch", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_drawGun, c"cg_drawGun", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_zoomFov, c"cg_zoomfov", c"22.5", CVAR_ARCHIVE as c_int),
    cv!(cg_fov, c"cg_fov", c"90", CVAR_ARCHIVE as c_int),
    cv!(cg_viewsize, c"cg_viewsize", c"100", CVAR_ARCHIVE as c_int),
    cv!(cg_stereoSeparation, c"cg_stereoSeparation", c"0.4", CVAR_ARCHIVE as c_int),
    cv!(cg_shadows, c"cg_shadows", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_gibs, c"cg_gibs", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_draw2D, c"cg_draw2D", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_drawStatus, c"cg_drawStatus", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_drawTimer, c"cg_drawTimer", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_drawFPS, c"cg_drawFPS", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_drawSnapshot, c"cg_drawSnapshot", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_draw3dIcons, c"cg_draw3dIcons", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_drawIcons, c"cg_drawIcons", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_drawAmmoWarning, c"cg_drawAmmoWarning", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_drawAttacker, c"cg_drawAttacker", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_drawCrosshair, c"cg_drawCrosshair", c"4", CVAR_ARCHIVE as c_int),
    cv!(cg_drawCrosshairNames, c"cg_drawCrosshairNames", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_drawRewards, c"cg_drawRewards", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_crosshairSize, c"cg_crosshairSize", c"24", CVAR_ARCHIVE as c_int),
    cv!(cg_crosshairHealth, c"cg_crosshairHealth", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_crosshairX, c"cg_crosshairX", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_crosshairY, c"cg_crosshairY", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_brassTime, c"cg_brassTime", c"2500", CVAR_ARCHIVE as c_int),
    cv!(cg_simpleItems, c"cg_simpleItems", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_addMarks, c"cg_marks", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_lagometer, c"cg_lagometer", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_railTrailTime, c"cg_railTrailTime", c"400", CVAR_ARCHIVE as c_int),
    cv!(cg_gun_x, c"cg_gunX", c"0", CVAR_CHEAT as c_int),
    cv!(cg_gun_y, c"cg_gunY", c"0", CVAR_CHEAT as c_int),
    cv!(cg_gun_z, c"cg_gunZ", c"0", CVAR_CHEAT as c_int),
    cv!(cg_centertime, c"cg_centertime", c"3", CVAR_CHEAT as c_int),
    cv!(cg_runpitch, c"cg_runpitch", c"0.002", CVAR_ARCHIVE as c_int),
    cv!(cg_runroll, c"cg_runroll", c"0.005", CVAR_ARCHIVE as c_int),
    cv!(cg_bobup, c"cg_bobup", c"0.005", CVAR_CHEAT as c_int),
    cv!(cg_bobpitch, c"cg_bobpitch", c"0.002", CVAR_ARCHIVE as c_int),
    cv!(cg_bobroll, c"cg_bobroll", c"0.002", CVAR_ARCHIVE as c_int),
    cv!(cg_swingSpeed, c"cg_swingSpeed", c"0.3", CVAR_CHEAT as c_int),
    cv!(cg_animSpeed, c"cg_animspeed", c"1", CVAR_CHEAT as c_int),
    cv!(cg_debugAnim, c"cg_debuganim", c"0", CVAR_CHEAT as c_int),
    cv!(cg_debugPosition, c"cg_debugposition", c"0", CVAR_CHEAT as c_int),
    cv!(cg_debugEvents, c"cg_debugevents", c"0", CVAR_CHEAT as c_int),
    cv!(cg_errorDecay, c"cg_errordecay", c"100", 0),
    cv!(cg_nopredict, c"cg_nopredict", c"0", 0),
    cv!(cg_noPlayerAnims, c"cg_noplayeranims", c"0", CVAR_CHEAT as c_int),
    cv!(cg_showmiss, c"cg_showmiss", c"0", 0),
    cv!(cg_footsteps, c"cg_footsteps", c"1", CVAR_CHEAT as c_int),
    cv!(cg_tracerChance, c"cg_tracerchance", c"0.4", CVAR_CHEAT as c_int),
    cv!(cg_tracerWidth, c"cg_tracerwidth", c"1", CVAR_CHEAT as c_int),
    cv!(cg_tracerLength, c"cg_tracerlength", c"100", CVAR_CHEAT as c_int),
    cv!(cg_thirdPersonRange, c"cg_thirdPersonRange", c"40", CVAR_CHEAT as c_int),
    cv!(cg_thirdPersonAngle, c"cg_thirdPersonAngle", c"0", CVAR_CHEAT as c_int),
    cv!(cg_thirdPerson, c"cg_thirdPerson", c"0", 0),
    cv!(cg_teamChatTime, c"cg_teamChatTime", c"3000", CVAR_ARCHIVE as c_int),
    cv!(cg_teamChatHeight, c"cg_teamChatHeight", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_forceModel, c"cg_forceModel", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_predictItems, c"cg_predictItems", c"1", CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)]
    cv!(cg_deferPlayers, c"cg_deferPlayers", c"0", CVAR_ARCHIVE as c_int),
    #[cfg(not(missionpack))]
    cv!(cg_deferPlayers, c"cg_deferPlayers", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_drawTeamOverlay, c"cg_drawTeamOverlay", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_teamOverlayUserinfo, c"teamoverlay", c"0", CVAR_ROM as c_int | CVAR_USERINFO as c_int),
    cv!(cg_stats, c"cg_stats", c"0", 0),
    cv!(cg_drawFriend, c"cg_drawFriend", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_teamChatsOnly, c"cg_teamChatsOnly", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_noVoiceChats, c"cg_noVoiceChats", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_noVoiceText, c"cg_noVoiceText", c"0", CVAR_ARCHIVE as c_int),
    // the following variables are created in other parts of the system,
    // but we also reference them here
    cv!(cg_buildScript, c"com_buildScript", c"0", 0), // force loading of all possible data amd error on failures
    cv!(cg_paused, c"cl_paused", c"0", CVAR_ROM as c_int),
    cv!(cg_blood, c"com_blood", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_synchronousClients, c"g_synchronousClients", c"0", 0), // communicated by systeminfo
    #[cfg(missionpack)]
    cv!(
        cg_redTeamName,
        c"g_redteam",
        DEFAULT_REDTEAM_NAME,
        CVAR_ARCHIVE as c_int | CVAR_SERVERINFO as c_int | CVAR_USERINFO as c_int
    ),
    #[cfg(missionpack)]
    cv!(
        cg_blueTeamName,
        c"g_blueteam",
        DEFAULT_BLUETEAM_NAME,
        CVAR_ARCHIVE as c_int | CVAR_SERVERINFO as c_int | CVAR_USERINFO as c_int
    ),
    #[cfg(missionpack)]
    cv!(cg_currentSelectedPlayer, c"cg_currentSelectedPlayer", c"0", CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)]
    cv!(cg_currentSelectedPlayerName, c"cg_currentSelectedPlayerName", c"", CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)]
    cv!(cg_singlePlayer, c"ui_singlePlayerActive", c"0", CVAR_USERINFO as c_int),
    #[cfg(missionpack)]
    cv!(cg_enableDust, c"g_enableDust", c"0", CVAR_SERVERINFO as c_int),
    #[cfg(missionpack)]
    cv!(cg_enableBreath, c"g_enableBreath", c"0", CVAR_SERVERINFO as c_int),
    #[cfg(missionpack)]
    cv!(cg_singlePlayerActive, c"ui_singlePlayerActive", c"0", CVAR_USERINFO as c_int),
    #[cfg(missionpack)]
    cv!(cg_recordSPDemo, c"ui_recordSPDemo", c"0", CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)]
    cv!(cg_recordSPDemoName, c"ui_recordSPDemoName", c"", CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)]
    cv!(cg_obeliskRespawnDelay, c"g_obeliskRespawnDelay", c"10", CVAR_SERVERINFO as c_int),
    #[cfg(missionpack)]
    cv!(cg_hudFiles, c"cg_hudFiles", c"ui/hud.txt", CVAR_ARCHIVE as c_int),
    cv!(cg_cameraOrbit, c"cg_cameraOrbit", c"0", CVAR_CHEAT as c_int),
    cv!(cg_cameraOrbitDelay, c"cg_cameraOrbitDelay", c"50", CVAR_ARCHIVE as c_int),
    cv!(cg_timescaleFadeEnd, c"cg_timescaleFadeEnd", c"1", 0),
    cv!(cg_timescaleFadeSpeed, c"cg_timescaleFadeSpeed", c"0", 0),
    cv!(cg_timescale, c"timescale", c"1", 0),
    cv!(cg_scorePlum, c"cg_scorePlums", c"1", CVAR_USERINFO as c_int | CVAR_ARCHIVE as c_int),
    cv!(cg_smoothClients, c"cg_smoothClients", c"0", CVAR_USERINFO as c_int | CVAR_ARCHIVE as c_int),
    cv!(cg_cameraMode, c"com_cameraMode", c"0", CVAR_CHEAT as c_int),
    cv!(pmove_fixed, c"pmove_fixed", c"0", 0),
    cv!(pmove_msec, c"pmove_msec", c"8", 0),
    cv!(cg_noTaunt, c"cg_noTaunt", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_noProjectileTrail, c"cg_noProjectileTrail", c"0", CVAR_ARCHIVE as c_int),
    cv!(cg_smallFont, c"ui_smallFont", c"0.25", CVAR_ARCHIVE as c_int),
    cv!(cg_bigFont, c"ui_bigFont", c"0.4", CVAR_ARCHIVE as c_int),
    cv!(cg_oldRail, c"cg_oldRail", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_oldRocket, c"cg_oldRocket", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_oldPlasma, c"cg_oldPlasma", c"1", CVAR_ARCHIVE as c_int),
    cv!(cg_trueLightning, c"cg_trueLightning", c"0.0", CVAR_ARCHIVE as c_int),
    //	{ &cg_pmove_fixed, "cg_pmove_fixed", "0", CVAR_USERINFO | CVAR_ARCHIVE }
];

/// CG_RegisterCvars
pub fn CG_RegisterCvars(cx: Cx) {
    let mut var = [0 as c_char; MAX_TOKEN_CHARS as usize];

    for cv in cvarTable.iter() {
        trap_Cvar_Register(Some((cv.vmCvar)(&mut cx.cv)), cv.cvarName, cv.defaultString, cv.cvarFlags);
    }

    // see if we are also running the server on this machine
    trap_Cvar_VariableStringBuffer(c"sv_running", &mut var);
    cx.cgs.localServer = atoi(&cstr(&var)) as qboolean;

    cx.forceModelModificationCount = cx.cv.cg_forceModel.modificationCount;

    let flags = CVAR_USERINFO as c_int | CVAR_ARCHIVE as c_int;
    trap_Cvar_Register(None, c"model", DEFAULT_MODEL, flags);
    trap_Cvar_Register(None, c"headmodel", DEFAULT_MODEL, flags);
    trap_Cvar_Register(None, c"team_model", DEFAULT_TEAM_MODEL, flags);
    trap_Cvar_Register(None, c"team_headmodel", DEFAULT_TEAM_HEAD, flags);
}

/// CG_ForceModelChange
fn CG_ForceModelChange(cx: Cx) {
    for i in 0..MAX_CLIENTS as c_int {
        let clientInfo = CG_ConfigString(cx, CS_PLAYERS as c_int + i);
        if clientInfo.is_empty() {
            continue;
        }
        CG_NewClientInfo(cx, i);
    }
}

/// CG_UpdateCvars
pub fn CG_UpdateCvars(cx: Cx) {
    for cv in cvarTable.iter() {
        trap_Cvar_Update((cv.vmCvar)(&mut cx.cv));
    }

    // check for modications here

    // If team overlay is on, ask for updates from the server.  If its off,
    // let the server know so we don't receive it
    if cx.drawTeamOverlayModificationCount != cx.cv.cg_drawTeamOverlay.modificationCount {
        cx.drawTeamOverlayModificationCount = cx.cv.cg_drawTeamOverlay.modificationCount;

        if cx.cv.cg_drawTeamOverlay.integer > 0 {
            trap_Cvar_Set(c"teamoverlay", c"1");
        } else {
            trap_Cvar_Set(c"teamoverlay", c"0");
        }
        // FIXME E3 HACK
        trap_Cvar_Set(c"teamoverlay", c"1");
    }

    // if force model changed
    if cx.forceModelModificationCount != cx.cv.cg_forceModel.modificationCount {
        cx.forceModelModificationCount = cx.cv.cg_forceModel.modificationCount;
        CG_ForceModelChange(cx);
    }
}

pub fn CG_CrosshairPlayer(cx: Cx) -> c_int {
    if cx.cg.time > cx.cg.crosshairClientTime.wrapping_add(1000) {
        return -1;
    }
    cx.cg.crosshairClientNum
}

pub fn CG_LastAttacker(cx: Cx) -> c_int {
    if cx.cg.attackerTime == 0 {
        return -1;
    }
    cx.cg.snap().ps.persistant[PERS_ATTACKER as usize]
}

/// The C vsprintf'd into a 1024-byte buffer: the message cut to fit it (see
/// the module comment)
fn clip(msg: &CStr) -> CString {
    let mut text = [0 as c_char; 1024];
    Q_strncpyz(&mut text, msg);
    cstr(&text).to_owned()
}

/// CG_Printf (cg_printf!)
pub fn CG_Printf(msg: &CStr) {
    trap_Print(&clip(msg));
}

/// CG_Error (cg_error!)
pub fn CG_Error(msg: &CStr) {
    trap_Error(&clip(msg));
}

// #ifndef CGAME_HARD_LINKED
// this is only here so the functions in q_shared.c and bg_*.c can link (FIXME)

/// Com_Error: the menu code's `Error` import (missionpack). Does not return
/// (trap_Error leaves vmMain).
#[cfg(missionpack)]
pub fn Com_Error(_level: c_int, msg: &CStr) -> ! {
    cg_error!(c"%s", &clip(msg));
    std::process::abort()
}

/// Com_Printf (com_printf!, the module's)
pub fn Com_Printf(msg: &CStr) {
    cg_printf!(c"%s", &clip(msg));
}

/// CG_Argv
pub fn CG_Argv(_cx: Cx, arg: c_int) -> CString {
    let mut buffer = [0 as c_char; MAX_STRING_CHARS as usize];

    trap_Argv(arg, &mut buffer);

    cstr(&buffer).to_owned()
}

//========================================================================

/// CG_RegisterItemSounds: the server says this item is used on this level
fn CG_RegisterItemSounds(itemNum: c_int) {
    let item = &bg_itemlist[itemNum as usize];

    if let Some(pickup_sound) = item.pickup_sound {
        trap_S_RegisterSound(pickup_sound, false);
    }

    // parse the space seperated precache string for other media
    let Some(sounds) = item.sounds else {
        return;
    };
    let s = sounds.to_bytes();

    let mut at = 0;
    while at < s.len() {
        let start = at;
        while at < s.len() && s[at] != b' ' {
            at += 1;
        }

        let data = &s[start..at];
        let len = data.len() as c_int;
        if len >= MAX_QPATH as c_int || len < 5 {
            cg_error!(c"PrecacheItem: %s has bad precache string", item.classname.unwrap_or(c""));
            return;
        }
        if at < s.len() {
            at += 1;
        }

        if data.ends_with(b"wav") {
            if let Ok(name) = CString::new(data) {
                trap_S_RegisterSound(&name, false);
            }
        }
    }
}

/// CG_RegisterSounds: called during a precache command
fn CG_RegisterSounds(cx: Cx) {
    let mut items = [0 as c_char; MAX_ITEMS as usize + 1];
    let mut name = [0 as c_char; MAX_QPATH as usize];

    // voice commands
    #[cfg(missionpack)]
    CG_LoadVoiceChats(cx);

    cx.cgs.media.oneMinuteSound = trap_S_RegisterSound(c"sound/feedback/1_minute.wav", true);
    cx.cgs.media.fiveMinuteSound = trap_S_RegisterSound(c"sound/feedback/5_minute.wav", true);
    cx.cgs.media.suddenDeathSound = trap_S_RegisterSound(c"sound/feedback/sudden_death.wav", true);
    cx.cgs.media.oneFragSound = trap_S_RegisterSound(c"sound/feedback/1_frag.wav", true);
    cx.cgs.media.twoFragSound = trap_S_RegisterSound(c"sound/feedback/2_frags.wav", true);
    cx.cgs.media.threeFragSound = trap_S_RegisterSound(c"sound/feedback/3_frags.wav", true);
    cx.cgs.media.count3Sound = trap_S_RegisterSound(c"sound/feedback/three.wav", true);
    cx.cgs.media.count2Sound = trap_S_RegisterSound(c"sound/feedback/two.wav", true);
    cx.cgs.media.count1Sound = trap_S_RegisterSound(c"sound/feedback/one.wav", true);
    cx.cgs.media.countFightSound = trap_S_RegisterSound(c"sound/feedback/fight.wav", true);
    cx.cgs.media.countPrepareSound = trap_S_RegisterSound(c"sound/feedback/prepare.wav", true);
    #[cfg(missionpack)]
    {
        cx.cgs.media.countPrepareTeamSound = trap_S_RegisterSound(c"sound/feedback/prepare_team.wav", true);
    }

    if cx.cgs.gametype >= GT_TEAM || cx.cv.cg_buildScript.integer != 0 {
        cx.cgs.media.captureAwardSound = trap_S_RegisterSound(c"sound/teamplay/flagcapture_yourteam.wav", true);
        cx.cgs.media.redLeadsSound = trap_S_RegisterSound(c"sound/feedback/redleads.wav", true);
        cx.cgs.media.blueLeadsSound = trap_S_RegisterSound(c"sound/feedback/blueleads.wav", true);
        cx.cgs.media.teamsTiedSound = trap_S_RegisterSound(c"sound/feedback/teamstied.wav", true);
        cx.cgs.media.hitTeamSound = trap_S_RegisterSound(c"sound/feedback/hit_teammate.wav", true);

        cx.cgs.media.redScoredSound = trap_S_RegisterSound(c"sound/teamplay/voc_red_scores.wav", true);
        cx.cgs.media.blueScoredSound = trap_S_RegisterSound(c"sound/teamplay/voc_blue_scores.wav", true);

        cx.cgs.media.captureYourTeamSound = trap_S_RegisterSound(c"sound/teamplay/flagcapture_yourteam.wav", true);
        cx.cgs.media.captureOpponentSound = trap_S_RegisterSound(c"sound/teamplay/flagcapture_opponent.wav", true);

        cx.cgs.media.returnYourTeamSound = trap_S_RegisterSound(c"sound/teamplay/flagreturn_yourteam.wav", true);
        cx.cgs.media.returnOpponentSound = trap_S_RegisterSound(c"sound/teamplay/flagreturn_opponent.wav", true);

        cx.cgs.media.takenYourTeamSound = trap_S_RegisterSound(c"sound/teamplay/flagtaken_yourteam.wav", true);
        cx.cgs.media.takenOpponentSound = trap_S_RegisterSound(c"sound/teamplay/flagtaken_opponent.wav", true);

        if cx.cgs.gametype == GT_CTF || cx.cv.cg_buildScript.integer != 0 {
            cx.cgs.media.redFlagReturnedSound = trap_S_RegisterSound(c"sound/teamplay/voc_red_returned.wav", true);
            cx.cgs.media.blueFlagReturnedSound = trap_S_RegisterSound(c"sound/teamplay/voc_blue_returned.wav", true);
            cx.cgs.media.enemyTookYourFlagSound = trap_S_RegisterSound(c"sound/teamplay/voc_enemy_flag.wav", true);
            cx.cgs.media.yourTeamTookEnemyFlagSound = trap_S_RegisterSound(c"sound/teamplay/voc_team_flag.wav", true);
        }

        #[cfg(missionpack)]
        {
            if cx.cgs.gametype == GT_1FCTF || cx.cv.cg_buildScript.integer != 0 {
                // FIXME: get a replacement for this sound ?
                cx.cgs.media.neutralFlagReturnedSound =
                    trap_S_RegisterSound(c"sound/teamplay/flagreturn_opponent.wav", true);
                cx.cgs.media.yourTeamTookTheFlagSound =
                    trap_S_RegisterSound(c"sound/teamplay/voc_team_1flag.wav", true);
                cx.cgs.media.enemyTookTheFlagSound = trap_S_RegisterSound(c"sound/teamplay/voc_enemy_1flag.wav", true);
            }

            if cx.cgs.gametype == GT_1FCTF || cx.cgs.gametype == GT_CTF || cx.cv.cg_buildScript.integer != 0 {
                cx.cgs.media.youHaveFlagSound = trap_S_RegisterSound(c"sound/teamplay/voc_you_flag.wav", true);
                cx.cgs.media.holyShitSound = trap_S_RegisterSound(c"sound/feedback/voc_holyshit.wav", true);
            }

            if cx.cgs.gametype == GT_OBELISK || cx.cv.cg_buildScript.integer != 0 {
                cx.cgs.media.yourBaseIsUnderAttackSound =
                    trap_S_RegisterSound(c"sound/teamplay/voc_base_attack.wav", true);
            }
        }
        #[cfg(not(missionpack))]
        {
            cx.cgs.media.youHaveFlagSound = trap_S_RegisterSound(c"sound/teamplay/voc_you_flag.wav", true);
            cx.cgs.media.holyShitSound = trap_S_RegisterSound(c"sound/feedback/voc_holyshit.wav", true);
            cx.cgs.media.neutralFlagReturnedSound =
                trap_S_RegisterSound(c"sound/teamplay/flagreturn_opponent.wav", true);
            cx.cgs.media.yourTeamTookTheFlagSound = trap_S_RegisterSound(c"sound/teamplay/voc_team_1flag.wav", true);
            cx.cgs.media.enemyTookTheFlagSound = trap_S_RegisterSound(c"sound/teamplay/voc_enemy_1flag.wav", true);
        }
    }

    cx.cgs.media.tracerSound = trap_S_RegisterSound(c"sound/weapons/machinegun/buletby1.wav", false);
    cx.cgs.media.selectSound = trap_S_RegisterSound(c"sound/weapons/change.wav", false);
    cx.cgs.media.wearOffSound = trap_S_RegisterSound(c"sound/items/wearoff.wav", false);
    cx.cgs.media.useNothingSound = trap_S_RegisterSound(c"sound/items/use_nothing.wav", false);
    cx.cgs.media.gibSound = trap_S_RegisterSound(c"sound/player/gibsplt1.wav", false);
    cx.cgs.media.gibBounce1Sound = trap_S_RegisterSound(c"sound/player/gibimp1.wav", false);
    cx.cgs.media.gibBounce2Sound = trap_S_RegisterSound(c"sound/player/gibimp2.wav", false);
    cx.cgs.media.gibBounce3Sound = trap_S_RegisterSound(c"sound/player/gibimp3.wav", false);

    #[cfg(missionpack)]
    {
        cx.cgs.media.useInvulnerabilitySound = trap_S_RegisterSound(c"sound/items/invul_activate.wav", false);
        cx.cgs.media.invulnerabilityImpactSound1 = trap_S_RegisterSound(c"sound/items/invul_impact_01.wav", false);
        cx.cgs.media.invulnerabilityImpactSound2 = trap_S_RegisterSound(c"sound/items/invul_impact_02.wav", false);
        cx.cgs.media.invulnerabilityImpactSound3 = trap_S_RegisterSound(c"sound/items/invul_impact_03.wav", false);
        cx.cgs.media.invulnerabilityJuicedSound = trap_S_RegisterSound(c"sound/items/invul_juiced.wav", false);
        cx.cgs.media.obeliskHitSound1 = trap_S_RegisterSound(c"sound/items/obelisk_hit_01.wav", false);
        cx.cgs.media.obeliskHitSound2 = trap_S_RegisterSound(c"sound/items/obelisk_hit_02.wav", false);
        cx.cgs.media.obeliskHitSound3 = trap_S_RegisterSound(c"sound/items/obelisk_hit_03.wav", false);
        cx.cgs.media.obeliskRespawnSound = trap_S_RegisterSound(c"sound/items/obelisk_respawn.wav", false);

        cx.cgs.media.ammoregenSound = trap_S_RegisterSound(c"sound/items/cl_ammoregen.wav", false);
        cx.cgs.media.doublerSound = trap_S_RegisterSound(c"sound/items/cl_doubler.wav", false);
        cx.cgs.media.guardSound = trap_S_RegisterSound(c"sound/items/cl_guard.wav", false);
        cx.cgs.media.scoutSound = trap_S_RegisterSound(c"sound/items/cl_scout.wav", false);
    }

    cx.cgs.media.teleInSound = trap_S_RegisterSound(c"sound/world/telein.wav", false);
    cx.cgs.media.teleOutSound = trap_S_RegisterSound(c"sound/world/teleout.wav", false);
    cx.cgs.media.respawnSound = trap_S_RegisterSound(c"sound/items/respawn1.wav", false);

    cx.cgs.media.noAmmoSound = trap_S_RegisterSound(c"sound/weapons/noammo.wav", false);

    cx.cgs.media.talkSound = trap_S_RegisterSound(c"sound/player/talk.wav", false);
    cx.cgs.media.landSound = trap_S_RegisterSound(c"sound/player/land1.wav", false);

    cx.cgs.media.hitSound = trap_S_RegisterSound(c"sound/feedback/hit.wav", false);
    #[cfg(missionpack)]
    {
        cx.cgs.media.hitSoundHighArmor = trap_S_RegisterSound(c"sound/feedback/hithi.wav", false);
        cx.cgs.media.hitSoundLowArmor = trap_S_RegisterSound(c"sound/feedback/hitlo.wav", false);
    }

    cx.cgs.media.impressiveSound = trap_S_RegisterSound(c"sound/feedback/impressive.wav", true);
    cx.cgs.media.excellentSound = trap_S_RegisterSound(c"sound/feedback/excellent.wav", true);
    cx.cgs.media.deniedSound = trap_S_RegisterSound(c"sound/feedback/denied.wav", true);
    cx.cgs.media.humiliationSound = trap_S_RegisterSound(c"sound/feedback/humiliation.wav", true);
    cx.cgs.media.assistSound = trap_S_RegisterSound(c"sound/feedback/assist.wav", true);
    cx.cgs.media.defendSound = trap_S_RegisterSound(c"sound/feedback/defense.wav", true);
    #[cfg(missionpack)]
    {
        cx.cgs.media.firstImpressiveSound = trap_S_RegisterSound(c"sound/feedback/first_impressive.wav", true);
        cx.cgs.media.firstExcellentSound = trap_S_RegisterSound(c"sound/feedback/first_excellent.wav", true);
        cx.cgs.media.firstHumiliationSound = trap_S_RegisterSound(c"sound/feedback/first_gauntlet.wav", true);
    }

    cx.cgs.media.takenLeadSound = trap_S_RegisterSound(c"sound/feedback/takenlead.wav", true);
    cx.cgs.media.tiedLeadSound = trap_S_RegisterSound(c"sound/feedback/tiedlead.wav", true);
    cx.cgs.media.lostLeadSound = trap_S_RegisterSound(c"sound/feedback/lostlead.wav", true);

    #[cfg(missionpack)]
    {
        cx.cgs.media.voteNow = trap_S_RegisterSound(c"sound/feedback/vote_now.wav", true);
        cx.cgs.media.votePassed = trap_S_RegisterSound(c"sound/feedback/vote_passed.wav", true);
        cx.cgs.media.voteFailed = trap_S_RegisterSound(c"sound/feedback/vote_failed.wav", true);
    }

    cx.cgs.media.watrInSound = trap_S_RegisterSound(c"sound/player/watr_in.wav", false);
    cx.cgs.media.watrOutSound = trap_S_RegisterSound(c"sound/player/watr_out.wav", false);
    cx.cgs.media.watrUnSound = trap_S_RegisterSound(c"sound/player/watr_un.wav", false);

    cx.cgs.media.jumpPadSound = trap_S_RegisterSound(c"sound/world/jumppad.wav", false);

    for i in 0..4 {
        let steps: [(footstep_t, &CStr); 7] = [
            (FOOTSTEP_NORMAL, c"sound/player/footsteps/step%i.wav"),
            (FOOTSTEP_BOOT, c"sound/player/footsteps/boot%i.wav"),
            (FOOTSTEP_FLESH, c"sound/player/footsteps/flesh%i.wav"),
            (FOOTSTEP_MECH, c"sound/player/footsteps/mech%i.wav"),
            (FOOTSTEP_ENERGY, c"sound/player/footsteps/energy%i.wav"),
            (FOOTSTEP_SPLASH, c"sound/player/footsteps/splash%i.wav"),
            (FOOTSTEP_METAL, c"sound/player/footsteps/clank%i.wav"),
        ];
        for (kind, fmt) in steps {
            com_sprintf!(&mut name, fmt, i + 1);
            cx.cgs.media.footsteps[kind as usize][i as usize] = trap_S_RegisterSound(&cstr(&name), false);
        }
    }

    // only register the items that the server says we need
    // (a strcpy in the C: see the module comment)
    Q_strncpyz(&mut items, &CG_ConfigString(cx, CS_ITEMS as c_int));

    let mut i: c_int = 1;
    while i < bg_numItems {
        //		if ( items[ i ] == '1' || cg_buildScript.integer ) {
        CG_RegisterItemSounds(i);
        //		}
        i += 1;
    }

    for i in 1..MAX_SOUNDS as c_int {
        let soundName = CG_ConfigString(cx, CS_SOUNDS as c_int + i);
        if soundName.is_empty() {
            break;
        }
        if soundName.to_bytes()[0] == b'*' {
            continue; // custom sound
        }
        cx.cgs.gameSounds[i as usize] = trap_S_RegisterSound(&soundName, false);
    }

    // FIXME: only needed with item
    cx.cgs.media.flightSound = trap_S_RegisterSound(c"sound/items/flight.wav", false);
    cx.cgs.media.medkitSound = trap_S_RegisterSound(c"sound/items/use_medkit.wav", false);
    cx.cgs.media.quadSound = trap_S_RegisterSound(c"sound/items/damage3.wav", false);
    cx.cgs.media.sfx_ric1 = trap_S_RegisterSound(c"sound/weapons/machinegun/ric1.wav", false);
    cx.cgs.media.sfx_ric2 = trap_S_RegisterSound(c"sound/weapons/machinegun/ric2.wav", false);
    cx.cgs.media.sfx_ric3 = trap_S_RegisterSound(c"sound/weapons/machinegun/ric3.wav", false);
    cx.cgs.media.sfx_railg = trap_S_RegisterSound(c"sound/weapons/railgun/railgf1a.wav", false);
    cx.cgs.media.sfx_rockexp = trap_S_RegisterSound(c"sound/weapons/rocket/rocklx1a.wav", false);
    cx.cgs.media.sfx_plasmaexp = trap_S_RegisterSound(c"sound/weapons/plasma/plasmx1a.wav", false);
    #[cfg(missionpack)]
    {
        cx.cgs.media.sfx_proxexp = trap_S_RegisterSound(c"sound/weapons/proxmine/wstbexpl.wav", false);
        cx.cgs.media.sfx_nghit = trap_S_RegisterSound(c"sound/weapons/nailgun/wnalimpd.wav", false);
        cx.cgs.media.sfx_nghitflesh = trap_S_RegisterSound(c"sound/weapons/nailgun/wnalimpl.wav", false);
        cx.cgs.media.sfx_nghitmetal = trap_S_RegisterSound(c"sound/weapons/nailgun/wnalimpm.wav", false);
        cx.cgs.media.sfx_chghit = trap_S_RegisterSound(c"sound/weapons/vulcan/wvulimpd.wav", false);
        cx.cgs.media.sfx_chghitflesh = trap_S_RegisterSound(c"sound/weapons/vulcan/wvulimpl.wav", false);
        cx.cgs.media.sfx_chghitmetal = trap_S_RegisterSound(c"sound/weapons/vulcan/wvulimpm.wav", false);
        cx.cgs.media.weaponHoverSound = trap_S_RegisterSound(c"sound/weapons/weapon_hover.wav", false);
        cx.cgs.media.kamikazeExplodeSound = trap_S_RegisterSound(c"sound/items/kam_explode.wav", false);
        cx.cgs.media.kamikazeImplodeSound = trap_S_RegisterSound(c"sound/items/kam_implode.wav", false);
        cx.cgs.media.kamikazeFarSound = trap_S_RegisterSound(c"sound/items/kam_explode_far.wav", false);
        cx.cgs.media.winnerSound = trap_S_RegisterSound(c"sound/feedback/voc_youwin.wav", false);
        cx.cgs.media.loserSound = trap_S_RegisterSound(c"sound/feedback/voc_youlose.wav", false);
        cx.cgs.media.youSuckSound = trap_S_RegisterSound(c"sound/misc/yousuck.wav", false);

        cx.cgs.media.wstbimplSound = trap_S_RegisterSound(c"sound/weapons/proxmine/wstbimpl.wav", false);
        cx.cgs.media.wstbimpmSound = trap_S_RegisterSound(c"sound/weapons/proxmine/wstbimpm.wav", false);
        cx.cgs.media.wstbimpdSound = trap_S_RegisterSound(c"sound/weapons/proxmine/wstbimpd.wav", false);
        cx.cgs.media.wstbactvSound = trap_S_RegisterSound(c"sound/weapons/proxmine/wstbactv.wav", false);
    }

    cx.cgs.media.regenSound = trap_S_RegisterSound(c"sound/items/regen.wav", false);
    cx.cgs.media.protectSound = trap_S_RegisterSound(c"sound/items/protect3.wav", false);
    cx.cgs.media.n_healthSound = trap_S_RegisterSound(c"sound/items/n_health.wav", false);
    cx.cgs.media.hgrenb1aSound = trap_S_RegisterSound(c"sound/weapons/grenade/hgrenb1a.wav", false);
    cx.cgs.media.hgrenb2aSound = trap_S_RegisterSound(c"sound/weapons/grenade/hgrenb2a.wav", false);

    #[cfg(missionpack)]
    {
        trap_S_RegisterSound(c"sound/player/james/death1.wav", false);
        trap_S_RegisterSound(c"sound/player/james/death2.wav", false);
        trap_S_RegisterSound(c"sound/player/james/death3.wav", false);
        trap_S_RegisterSound(c"sound/player/james/jump1.wav", false);
        trap_S_RegisterSound(c"sound/player/james/pain25_1.wav", false);
        trap_S_RegisterSound(c"sound/player/james/pain75_1.wav", false);
        trap_S_RegisterSound(c"sound/player/james/pain100_1.wav", false);
        trap_S_RegisterSound(c"sound/player/james/falling1.wav", false);
        trap_S_RegisterSound(c"sound/player/james/gasp.wav", false);
        trap_S_RegisterSound(c"sound/player/james/drown.wav", false);
        trap_S_RegisterSound(c"sound/player/james/fall1.wav", false);
        trap_S_RegisterSound(c"sound/player/james/taunt.wav", false);

        trap_S_RegisterSound(c"sound/player/janet/death1.wav", false);
        trap_S_RegisterSound(c"sound/player/janet/death2.wav", false);
        trap_S_RegisterSound(c"sound/player/janet/death3.wav", false);
        trap_S_RegisterSound(c"sound/player/janet/jump1.wav", false);
        trap_S_RegisterSound(c"sound/player/janet/pain25_1.wav", false);
        trap_S_RegisterSound(c"sound/player/janet/pain75_1.wav", false);
        trap_S_RegisterSound(c"sound/player/janet/pain100_1.wav", false);
        trap_S_RegisterSound(c"sound/player/janet/falling1.wav", false);
        trap_S_RegisterSound(c"sound/player/janet/gasp.wav", false);
        trap_S_RegisterSound(c"sound/player/janet/drown.wav", false);
        trap_S_RegisterSound(c"sound/player/janet/fall1.wav", false);
        trap_S_RegisterSound(c"sound/player/janet/taunt.wav", false);
    }
}

//===================================================================================

const sb_nums: [&CStr; 11] = [
    c"gfx/2d/numbers/zero_32b",
    c"gfx/2d/numbers/one_32b",
    c"gfx/2d/numbers/two_32b",
    c"gfx/2d/numbers/three_32b",
    c"gfx/2d/numbers/four_32b",
    c"gfx/2d/numbers/five_32b",
    c"gfx/2d/numbers/six_32b",
    c"gfx/2d/numbers/seven_32b",
    c"gfx/2d/numbers/eight_32b",
    c"gfx/2d/numbers/nine_32b",
    c"gfx/2d/numbers/minus_32b",
];

/// memset( cg_items, 0, sizeof( cg_items ) ) and cg_weapons
fn clear_items_and_weapons(cx: Cx) {
    for item in cx.cg_items.iter_mut() {
        *item = q3zero::zeroed();
    }
    for weapon in cx.cg_weapons.iter_mut() {
        *weapon = q3zero::zeroed();
    }
}

/// CG_RegisterGraphics: this function may execute for a couple of minutes
/// with a slow disk.
fn CG_RegisterGraphics(cx: Cx) {
    let mut items = [0 as c_char; MAX_ITEMS as usize + 1];

    // clear any references to old media
    cx.cg.refdef = refdef_t::default();
    trap_R_ClearScene();

    let mapname = cstr(&cx.cgs.mapname).to_owned();
    CG_LoadingString(cx, &mapname);

    trap_R_LoadWorldMap(&mapname);

    // precache status bar pics
    CG_LoadingString(cx, c"game media");

    for i in 0..11 {
        cx.cgs.media.numberShaders[i] = trap_R_RegisterShader(sb_nums[i]);
    }

    cx.cgs.media.botSkillShaders[0] = trap_R_RegisterShader(c"menu/art/skill1.tga");
    cx.cgs.media.botSkillShaders[1] = trap_R_RegisterShader(c"menu/art/skill2.tga");
    cx.cgs.media.botSkillShaders[2] = trap_R_RegisterShader(c"menu/art/skill3.tga");
    cx.cgs.media.botSkillShaders[3] = trap_R_RegisterShader(c"menu/art/skill4.tga");
    cx.cgs.media.botSkillShaders[4] = trap_R_RegisterShader(c"menu/art/skill5.tga");

    cx.cgs.media.viewBloodShader = trap_R_RegisterShader(c"viewBloodBlend");

    cx.cgs.media.deferShader = trap_R_RegisterShaderNoMip(c"gfx/2d/defer.tga");

    cx.cgs.media.scoreboardName = trap_R_RegisterShaderNoMip(c"menu/tab/name.tga");
    cx.cgs.media.scoreboardPing = trap_R_RegisterShaderNoMip(c"menu/tab/ping.tga");
    cx.cgs.media.scoreboardScore = trap_R_RegisterShaderNoMip(c"menu/tab/score.tga");
    cx.cgs.media.scoreboardTime = trap_R_RegisterShaderNoMip(c"menu/tab/time.tga");

    cx.cgs.media.smokePuffShader = trap_R_RegisterShader(c"smokePuff");
    cx.cgs.media.shotgunSmokePuffShader = trap_R_RegisterShader(c"shotgunSmokePuff");
    #[cfg(missionpack)]
    {
        cx.cgs.media.nailPuffShader = trap_R_RegisterShader(c"nailtrail");
        cx.cgs.media.blueProxMine = trap_R_RegisterModel(c"models/weaphits/proxmineb.md3");
    }
    cx.cgs.media.plasmaBallShader = trap_R_RegisterShader(c"sprites/plasma1");
    cx.cgs.media.bloodTrailShader = trap_R_RegisterShader(c"bloodTrail");
    cx.cgs.media.lagometerShader = trap_R_RegisterShader(c"lagometer");
    cx.cgs.media.connectionShader = trap_R_RegisterShader(c"disconnected");

    cx.cgs.media.waterBubbleShader = trap_R_RegisterShader(c"waterBubble");

    cx.cgs.media.tracerShader = trap_R_RegisterShader(c"gfx/misc/tracer");
    cx.cgs.media.selectShader = trap_R_RegisterShader(c"gfx/2d/select");

    for i in 0..NUM_CROSSHAIRS as c_int {
        cx.cgs.media.crosshairShader[i as usize] =
            trap_R_RegisterShader(&va!(c"gfx/2d/crosshair%c", b'a' as c_int + i));
    }

    cx.cgs.media.backTileShader = trap_R_RegisterShader(c"gfx/2d/backtile");
    cx.cgs.media.noammoShader = trap_R_RegisterShader(c"icons/noammo");

    // powerup shaders
    cx.cgs.media.quadShader = trap_R_RegisterShader(c"powerups/quad");
    cx.cgs.media.quadWeaponShader = trap_R_RegisterShader(c"powerups/quadWeapon");
    cx.cgs.media.battleSuitShader = trap_R_RegisterShader(c"powerups/battleSuit");
    cx.cgs.media.battleWeaponShader = trap_R_RegisterShader(c"powerups/battleWeapon");
    cx.cgs.media.invisShader = trap_R_RegisterShader(c"powerups/invisibility");
    cx.cgs.media.regenShader = trap_R_RegisterShader(c"powerups/regen");
    cx.cgs.media.hastePuffShader = trap_R_RegisterShader(c"hasteSmokePuff");

    if mp_else!(
        cx.cgs.gametype == GT_CTF
            || cx.cgs.gametype == GT_1FCTF
            || cx.cgs.gametype == GT_HARVESTER
            || cx.cv.cg_buildScript.integer != 0,
        cx.cgs.gametype == GT_CTF || cx.cv.cg_buildScript.integer != 0
    ) {
        cx.cgs.media.redCubeModel = trap_R_RegisterModel(c"models/powerups/orb/r_orb.md3");
        cx.cgs.media.blueCubeModel = trap_R_RegisterModel(c"models/powerups/orb/b_orb.md3");
        cx.cgs.media.redCubeIcon = trap_R_RegisterShader(c"icons/skull_red");
        cx.cgs.media.blueCubeIcon = trap_R_RegisterShader(c"icons/skull_blue");
    }

    if mp_else!(
        cx.cgs.gametype == GT_CTF
            || cx.cgs.gametype == GT_1FCTF
            || cx.cgs.gametype == GT_HARVESTER
            || cx.cv.cg_buildScript.integer != 0,
        cx.cgs.gametype == GT_CTF || cx.cv.cg_buildScript.integer != 0
    ) {
        cx.cgs.media.redFlagModel = trap_R_RegisterModel(c"models/flags/r_flag.md3");
        cx.cgs.media.blueFlagModel = trap_R_RegisterModel(c"models/flags/b_flag.md3");
        cx.cgs.media.redFlagShader[0] = trap_R_RegisterShaderNoMip(c"icons/iconf_red1");
        cx.cgs.media.redFlagShader[1] = trap_R_RegisterShaderNoMip(c"icons/iconf_red2");
        cx.cgs.media.redFlagShader[2] = trap_R_RegisterShaderNoMip(c"icons/iconf_red3");
        cx.cgs.media.blueFlagShader[0] = trap_R_RegisterShaderNoMip(c"icons/iconf_blu1");
        cx.cgs.media.blueFlagShader[1] = trap_R_RegisterShaderNoMip(c"icons/iconf_blu2");
        cx.cgs.media.blueFlagShader[2] = trap_R_RegisterShaderNoMip(c"icons/iconf_blu3");
        #[cfg(missionpack)]
        {
            cx.cgs.media.flagPoleModel = trap_R_RegisterModel(c"models/flag2/flagpole.md3");
            cx.cgs.media.flagFlapModel = trap_R_RegisterModel(c"models/flag2/flagflap3.md3");

            cx.cgs.media.redFlagFlapSkin = trap_R_RegisterSkin(c"models/flag2/red.skin");
            cx.cgs.media.blueFlagFlapSkin = trap_R_RegisterSkin(c"models/flag2/blue.skin");
            cx.cgs.media.neutralFlagFlapSkin = trap_R_RegisterSkin(c"models/flag2/white.skin");

            cx.cgs.media.redFlagBaseModel = trap_R_RegisterModel(c"models/mapobjects/flagbase/red_base.md3");
            cx.cgs.media.blueFlagBaseModel = trap_R_RegisterModel(c"models/mapobjects/flagbase/blue_base.md3");
            cx.cgs.media.neutralFlagBaseModel = trap_R_RegisterModel(c"models/mapobjects/flagbase/ntrl_base.md3");
        }
    }

    #[cfg(missionpack)]
    {
        if cx.cgs.gametype == GT_1FCTF || cx.cv.cg_buildScript.integer != 0 {
            cx.cgs.media.neutralFlagModel = trap_R_RegisterModel(c"models/flags/n_flag.md3");
            cx.cgs.media.flagShader[0] = trap_R_RegisterShaderNoMip(c"icons/iconf_neutral1");
            cx.cgs.media.flagShader[1] = trap_R_RegisterShaderNoMip(c"icons/iconf_red2");
            cx.cgs.media.flagShader[2] = trap_R_RegisterShaderNoMip(c"icons/iconf_blu2");
            cx.cgs.media.flagShader[3] = trap_R_RegisterShaderNoMip(c"icons/iconf_neutral3");
        }

        if cx.cgs.gametype == GT_OBELISK || cx.cv.cg_buildScript.integer != 0 {
            cx.cgs.media.overloadBaseModel = trap_R_RegisterModel(c"models/powerups/overload_base.md3");
            cx.cgs.media.overloadTargetModel = trap_R_RegisterModel(c"models/powerups/overload_target.md3");
            cx.cgs.media.overloadLightsModel = trap_R_RegisterModel(c"models/powerups/overload_lights.md3");
            cx.cgs.media.overloadEnergyModel = trap_R_RegisterModel(c"models/powerups/overload_energy.md3");
        }

        if cx.cgs.gametype == GT_HARVESTER || cx.cv.cg_buildScript.integer != 0 {
            cx.cgs.media.harvesterModel = trap_R_RegisterModel(c"models/powerups/harvester/harvester.md3");
            cx.cgs.media.harvesterRedSkin = trap_R_RegisterSkin(c"models/powerups/harvester/red.skin");
            cx.cgs.media.harvesterBlueSkin = trap_R_RegisterSkin(c"models/powerups/harvester/blue.skin");
            cx.cgs.media.harvesterNeutralModel = trap_R_RegisterModel(c"models/powerups/obelisk/obelisk.md3");
        }

        cx.cgs.media.redKamikazeShader = trap_R_RegisterShader(c"models/weaphits/kamikred");
        cx.cgs.media.dustPuffShader = trap_R_RegisterShader(c"hasteSmokePuff");
    }

    if cx.cgs.gametype >= GT_TEAM || cx.cv.cg_buildScript.integer != 0 {
        cx.cgs.media.friendShader = trap_R_RegisterShader(c"sprites/foe");
        cx.cgs.media.redQuadShader = trap_R_RegisterShader(c"powerups/blueflag");
        cx.cgs.media.teamStatusBar = trap_R_RegisterShader(c"gfx/2d/colorbar.tga");
        #[cfg(missionpack)]
        {
            cx.cgs.media.blueKamikazeShader = trap_R_RegisterShader(c"models/weaphits/kamikblu");
        }
    }

    cx.cgs.media.armorModel = trap_R_RegisterModel(c"models/powerups/armor/armor_yel.md3");
    cx.cgs.media.armorIcon = trap_R_RegisterShaderNoMip(c"icons/iconr_yellow");

    cx.cgs.media.machinegunBrassModel = trap_R_RegisterModel(c"models/weapons2/shells/m_shell.md3");
    cx.cgs.media.shotgunBrassModel = trap_R_RegisterModel(c"models/weapons2/shells/s_shell.md3");

    cx.cgs.media.gibAbdomen = trap_R_RegisterModel(c"models/gibs/abdomen.md3");
    cx.cgs.media.gibArm = trap_R_RegisterModel(c"models/gibs/arm.md3");
    cx.cgs.media.gibChest = trap_R_RegisterModel(c"models/gibs/chest.md3");
    cx.cgs.media.gibFist = trap_R_RegisterModel(c"models/gibs/fist.md3");
    cx.cgs.media.gibFoot = trap_R_RegisterModel(c"models/gibs/foot.md3");
    cx.cgs.media.gibForearm = trap_R_RegisterModel(c"models/gibs/forearm.md3");
    cx.cgs.media.gibIntestine = trap_R_RegisterModel(c"models/gibs/intestine.md3");
    cx.cgs.media.gibLeg = trap_R_RegisterModel(c"models/gibs/leg.md3");
    cx.cgs.media.gibSkull = trap_R_RegisterModel(c"models/gibs/skull.md3");
    cx.cgs.media.gibBrain = trap_R_RegisterModel(c"models/gibs/brain.md3");

    cx.cgs.media.smoke2 = trap_R_RegisterModel(c"models/weapons2/shells/s_shell.md3");

    cx.cgs.media.balloonShader = trap_R_RegisterShader(c"sprites/balloon3");

    cx.cgs.media.bloodExplosionShader = trap_R_RegisterShader(c"bloodExplosion");

    cx.cgs.media.bulletFlashModel = trap_R_RegisterModel(c"models/weaphits/bullet.md3");
    cx.cgs.media.ringFlashModel = trap_R_RegisterModel(c"models/weaphits/ring02.md3");
    cx.cgs.media.dishFlashModel = trap_R_RegisterModel(c"models/weaphits/boom01.md3");
    #[cfg(missionpack)]
    {
        cx.cgs.media.teleportEffectModel = trap_R_RegisterModel(c"models/powerups/pop.md3");
    }
    #[cfg(not(missionpack))]
    {
        cx.cgs.media.teleportEffectModel = trap_R_RegisterModel(c"models/misc/telep.md3");
        cx.cgs.media.teleportEffectShader = trap_R_RegisterShader(c"teleportEffect");
    }
    #[cfg(missionpack)]
    {
        cx.cgs.media.kamikazeEffectModel = trap_R_RegisterModel(c"models/weaphits/kamboom2.md3");
        cx.cgs.media.kamikazeShockWave = trap_R_RegisterModel(c"models/weaphits/kamwave.md3");
        cx.cgs.media.kamikazeHeadModel = trap_R_RegisterModel(c"models/powerups/kamikazi.md3");
        cx.cgs.media.kamikazeHeadTrail = trap_R_RegisterModel(c"models/powerups/trailtest.md3");
        cx.cgs.media.guardPowerupModel = trap_R_RegisterModel(c"models/powerups/guard_player.md3");
        cx.cgs.media.scoutPowerupModel = trap_R_RegisterModel(c"models/powerups/scout_player.md3");
        cx.cgs.media.doublerPowerupModel = trap_R_RegisterModel(c"models/powerups/doubler_player.md3");
        cx.cgs.media.ammoRegenPowerupModel = trap_R_RegisterModel(c"models/powerups/ammo_player.md3");
        cx.cgs.media.invulnerabilityImpactModel = trap_R_RegisterModel(c"models/powerups/shield/impact.md3");
        cx.cgs.media.invulnerabilityJuicedModel = trap_R_RegisterModel(c"models/powerups/shield/juicer.md3");
        cx.cgs.media.medkitUsageModel = trap_R_RegisterModel(c"models/powerups/regen.md3");
        cx.cgs.media.heartShader = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/selectedhealth.tga");
    }

    cx.cgs.media.invulnerabilityPowerupModel = trap_R_RegisterModel(c"models/powerups/shield/shield.md3");
    cx.cgs.media.medalImpressive = trap_R_RegisterShaderNoMip(c"medal_impressive");
    cx.cgs.media.medalExcellent = trap_R_RegisterShaderNoMip(c"medal_excellent");
    cx.cgs.media.medalGauntlet = trap_R_RegisterShaderNoMip(c"medal_gauntlet");
    cx.cgs.media.medalDefend = trap_R_RegisterShaderNoMip(c"medal_defend");
    cx.cgs.media.medalAssist = trap_R_RegisterShaderNoMip(c"medal_assist");
    cx.cgs.media.medalCapture = trap_R_RegisterShaderNoMip(c"medal_capture");

    clear_items_and_weapons(cx);

    // only register the items that the server says we need
    // (a strcpy in the C: see the module comment)
    Q_strncpyz(&mut items, &CG_ConfigString(cx, CS_ITEMS as c_int));

    let mut i: c_int = 1;
    while i < bg_numItems {
        if items[i as usize] == b'1' as c_char || cx.cv.cg_buildScript.integer != 0 {
            CG_LoadingItem(cx, i);
            CG_RegisterItemVisuals(cx, i);
        }
        i += 1;
    }

    // wall marks
    cx.cgs.media.bulletMarkShader = trap_R_RegisterShader(c"gfx/damage/bullet_mrk");
    cx.cgs.media.burnMarkShader = trap_R_RegisterShader(c"gfx/damage/burn_med_mrk");
    cx.cgs.media.holeMarkShader = trap_R_RegisterShader(c"gfx/damage/hole_lg_mrk");
    cx.cgs.media.energyMarkShader = trap_R_RegisterShader(c"gfx/damage/plasma_mrk");
    cx.cgs.media.shadowMarkShader = trap_R_RegisterShader(c"markShadow");
    cx.cgs.media.wakeMarkShader = trap_R_RegisterShader(c"wake");
    cx.cgs.media.bloodMarkShader = trap_R_RegisterShader(c"bloodMark");

    // register the inline models
    cx.cgs.numInlineModels = trap_CM_NumInlineModels();
    let mut i: c_int = 1;
    while i < cx.cgs.numInlineModels {
        let mut name = [0 as c_char; 10];
        let mut mins: vec3_t = [0.0; 3];
        let mut maxs: vec3_t = [0.0; 3];

        com_sprintf!(&mut name, c"*%i", i);
        cx.cgs.inlineDrawModel[i as usize] = trap_R_RegisterModel(&cstr(&name));
        trap_R_ModelBounds(cx.cgs.inlineDrawModel[i as usize], &mut mins, &mut maxs);
        for j in 0..3 {
            cx.cgs.inlineModelMidpoints[i as usize][j] = mins[j] + 0.5 * (maxs[j] - mins[j]);
        }
        i += 1;
    }

    // register all the server specified models
    for i in 1..MAX_MODELS as c_int {
        let modelName = CG_ConfigString(cx, CS_MODELS as c_int + i);
        if modelName.is_empty() {
            break;
        }
        cx.cgs.gameModels[i as usize] = trap_R_RegisterModel(&modelName);
    }

    #[cfg(missionpack)]
    {
        // new stuff
        cx.cgs.media.patrolShader = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/patrol.tga");
        cx.cgs.media.assaultShader = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/assault.tga");
        cx.cgs.media.campShader = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/camp.tga");
        cx.cgs.media.followShader = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/follow.tga");
        cx.cgs.media.defendShader = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/defend.tga");
        cx.cgs.media.teamLeaderShader = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/team_leader.tga");
        cx.cgs.media.retrieveShader = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/retrieve.tga");
        cx.cgs.media.escortShader = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/escort.tga");
        cx.cgs.media.cursor = trap_R_RegisterShaderNoMip(c"menu/art/3_cursor2");
        cx.cgs.media.sizeCursor = trap_R_RegisterShaderNoMip(c"ui/assets/sizecursor.tga");
        cx.cgs.media.selectCursor = trap_R_RegisterShaderNoMip(c"ui/assets/selectcursor.tga");
        cx.cgs.media.flagShaders[0] = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/flag_in_base.tga");
        cx.cgs.media.flagShaders[1] = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/flag_capture.tga");
        cx.cgs.media.flagShaders[2] = trap_R_RegisterShaderNoMip(c"ui/assets/statusbar/flag_missing.tga");

        trap_R_RegisterModel(c"models/players/james/lower.md3");
        trap_R_RegisterModel(c"models/players/james/upper.md3");
        trap_R_RegisterModel(c"models/players/heads/james/james.md3");

        trap_R_RegisterModel(c"models/players/janet/lower.md3");
        trap_R_RegisterModel(c"models/players/janet/upper.md3");
        trap_R_RegisterModel(c"models/players/heads/janet/janet.md3");
    }
    CG_ClearParticles(cx);
    /*
    for (i=1; i<MAX_PARTICLES_AREAS; i++)
    {
        {
            int rval;

            rval = CG_NewParticleArea ( CS_PARTICLES + i);
            if (!rval)
                break;
        }
    }
    */
}

/// CG_BuildSpectatorString
pub fn CG_BuildSpectatorString(cx: Cx) {
    cx.cg.spectatorList[0] = 0;
    for i in 0..MAX_CLIENTS as usize {
        if cx.cgs.clientinfo[i].infoValid != 0 && cx.cgs.clientinfo[i].team == TEAM_SPECTATOR {
            let entry = va!(c"%s     ", cstr(&cx.cgs.clientinfo[i].name));
            Q_strcat(&mut cx.cg.spectatorList, &entry);
        }
    }
    let i = cstr(&cx.cg.spectatorList).to_bytes().len() as c_int;
    if i != cx.cg.spectatorLen {
        cx.cg.spectatorLen = i;
        cx.cg.spectatorWidth = -1.0;
    }
}

/// CG_RegisterClients
fn CG_RegisterClients(cx: Cx) {
    CG_LoadingClient(cx, cx.cg.clientNum);
    CG_NewClientInfo(cx, cx.cg.clientNum);

    for i in 0..MAX_CLIENTS as c_int {
        if cx.cg.clientNum == i {
            continue;
        }

        let clientInfo = CG_ConfigString(cx, CS_PLAYERS as c_int + i);
        if clientInfo.is_empty() {
            continue;
        }
        CG_LoadingClient(cx, i);
        CG_NewClientInfo(cx, i);
    }
    CG_BuildSpectatorString(cx);
}

//===========================================================================

/// CG_ConfigString: the configstring, as an owned string (the C returned a
/// pointer into cgs.gameState)
pub fn CG_ConfigString(cx: Cx, index: c_int) -> CString {
    if index < 0 || index >= MAX_CONFIGSTRINGS as c_int {
        cg_error!(c"CG_ConfigString: bad index: %i", index);
    }
    let offset = cx.cgs.gameState.stringOffsets[index as usize];
    cstr(&cx.cgs.gameState.stringData[offset as usize..]).to_owned()
}

//==================================================================

/// CG_StartMusic
pub fn CG_StartMusic(cx: Cx) {
    let mut parm1 = [0 as c_char; MAX_QPATH as usize];
    let mut parm2 = [0 as c_char; MAX_QPATH as usize];

    // start the background music
    let music: Vec<c_char> =
        CG_ConfigString(cx, CS_MUSIC as c_int).as_bytes_with_nul().iter().map(|&b| b as c_char).collect();
    let mut s: Option<&[c_char]> = Some(&music);
    Q_strncpyz(&mut parm1, &COM_Parse(&mut s));
    Q_strncpyz(&mut parm2, &COM_Parse(&mut s));

    trap_S_StartBackgroundTrack(&cstr(&parm1), &cstr(&parm2));
}

#[cfg(missionpack)]
pub use mp::*;

#[cfg(missionpack)]
mod mp {
    use super::*;

    /// A string of ui_shared's pool (String_Alloc's result; "" for none)
    fn pool(cx: Cx, p: Option<PStr>) -> CString {
        match p {
            Some(p) => cx.ui().str(p).to_owned(),
            None => CString::default(),
        }
    }

    /// `PC_*_Parse(cx, handle, &mut cx.dc().field)`: parsed into a copy of the field (the parser
    /// takes the display context too), stored back whether it parsed or not
    macro_rules! parse_dc {
        ($cx:expr, $f:ident, $handle:expr, $($field:tt)+) => {{
            let mut v = $cx.dc().$($field)+;
            let ok = $f($cx, $handle, &mut v);
            $cx.dc_mut().$($field)+ = v;
            ok
        }};
    }

    /// A C string constant of ui_shared_h.rs
    fn asset(b: &'static [u8]) -> &'static CStr {
        CStr::from_bytes_with_nul(b).unwrap_or(c"")
    }

    //
    // ==============================
    // new hud stuff ( mission pack )
    // ==============================
    //
    pub fn CG_Asset_Parse(mut cx: Cx, handle: c_int) -> qboolean {
        let mut token: pc_token_t = q3zero::zeroed();
        let mut tempStr: Option<PStr> = None;
        let is = |t: &pc_token_t, s: &CStr| Q_stricmp(&cstr(&t.string), s) == 0;

        if trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }
        if Q_stricmp(&cstr(&token.string), c"{") != 0 {
            return qfalse;
        }

        loop {
            if trap_PC_ReadToken(handle, &mut token) == 0 {
                return qfalse;
            }

            if is(&token, c"}") {
                return qtrue;
            }

            // font
            if is(&token, c"font") {
                let mut pointSize: c_int = 0;
                if PC_String_Parse(cx, handle, &mut tempStr) == 0 || PC_Int_Parse(cx, handle, &mut pointSize) == 0 {
                    return qfalse;
                }
                let name = pool(cx, tempStr);
                let mut font = cx.dc().Assets.textFont;
                trap_R_RegisterFont(&name, pointSize, &mut font);
                cx.dc_mut().Assets.textFont = font;
                continue;
            }

            // smallFont
            if is(&token, c"smallFont") {
                let mut pointSize: c_int = 0;
                if PC_String_Parse(cx, handle, &mut tempStr) == 0 || PC_Int_Parse(cx, handle, &mut pointSize) == 0 {
                    return qfalse;
                }
                let name = pool(cx, tempStr);
                let mut font = cx.dc().Assets.smallFont;
                trap_R_RegisterFont(&name, pointSize, &mut font);
                cx.dc_mut().Assets.smallFont = font;
                continue;
            }

            // font
            if is(&token, c"bigfont") {
                let mut pointSize: c_int = 0;
                if PC_String_Parse(cx, handle, &mut tempStr) == 0 || PC_Int_Parse(cx, handle, &mut pointSize) == 0 {
                    return qfalse;
                }
                let name = pool(cx, tempStr);
                let mut font = cx.dc().Assets.bigFont;
                trap_R_RegisterFont(&name, pointSize, &mut font);
                cx.dc_mut().Assets.bigFont = font;
                continue;
            }

            // gradientbar
            if is(&token, c"gradientbar") {
                if PC_String_Parse(cx, handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cx.dc_mut().Assets.gradientBar = trap_R_RegisterShaderNoMip(&pool(cx, tempStr));
                continue;
            }

            // enterMenuSound
            if is(&token, c"menuEnterSound") {
                if PC_String_Parse(cx, handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cx.dc_mut().Assets.menuEnterSound = trap_S_RegisterSound(&pool(cx, tempStr), false);
                continue;
            }

            // exitMenuSound
            if is(&token, c"menuExitSound") {
                if PC_String_Parse(cx, handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cx.dc_mut().Assets.menuExitSound = trap_S_RegisterSound(&pool(cx, tempStr), false);
                continue;
            }

            // itemFocusSound
            if is(&token, c"itemFocusSound") {
                if PC_String_Parse(cx, handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cx.dc_mut().Assets.itemFocusSound = trap_S_RegisterSound(&pool(cx, tempStr), false);
                continue;
            }

            // menuBuzzSound
            if is(&token, c"menuBuzzSound") {
                if PC_String_Parse(cx, handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cx.dc_mut().Assets.menuBuzzSound = trap_S_RegisterSound(&pool(cx, tempStr), false);
                continue;
            }

            if is(&token, c"cursor") {
                if parse_dc!(cx, PC_String_Parse, handle, Assets.cursorStr) == 0 {
                    return qfalse;
                }
                cx.dc_mut().Assets.cursor = {
                    let name = pool(cx, cx.dc().Assets.cursorStr);
                    trap_R_RegisterShaderNoMip(&name)
                };
                continue;
            }

            if is(&token, c"fadeClamp") {
                if parse_dc!(cx, PC_Float_Parse, handle, Assets.fadeClamp) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c"fadeCycle") {
                if parse_dc!(cx, PC_Int_Parse, handle, Assets.fadeCycle) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c"fadeAmount") {
                if parse_dc!(cx, PC_Float_Parse, handle, Assets.fadeAmount) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c"shadowX") {
                if parse_dc!(cx, PC_Float_Parse, handle, Assets.shadowX) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c"shadowY") {
                if parse_dc!(cx, PC_Float_Parse, handle, Assets.shadowY) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c"shadowColor") {
                if parse_dc!(cx, PC_Color_Parse, handle, Assets.shadowColor) == 0 {
                    return qfalse;
                }
                cx.dc_mut().Assets.shadowFadeClamp = cx.dc().Assets.shadowColor[3];
                continue;
            }
        }
    }

    pub fn CG_ParseMenu(cx: Cx, menuFile: &CStr) {
        let mut token: pc_token_t = q3zero::zeroed();

        let mut handle = trap_PC_LoadSource(menuFile);
        if handle == 0 {
            handle = trap_PC_LoadSource(c"ui/testhud.menu");
        }
        if handle == 0 {
            return;
        }

        loop {
            if trap_PC_ReadToken(handle, &mut token) == 0 {
                break;
            }

            //if ( Q_stricmp( token, "{" ) ) {
            //	Com_Printf( "Missing { in menu file\n" );
            //	break;
            //}

            //if ( menuCount == MAX_MENUS ) {
            //	Com_Printf( "Too many menus!\n" );
            //	break;
            //}

            if token.string[0] == b'}' as c_char {
                break;
            }

            if Q_stricmp(&cstr(&token.string), c"assetGlobalDef") == 0 {
                if CG_Asset_Parse(cx, handle) != 0 {
                    continue;
                } else {
                    break;
                }
            }

            if Q_stricmp(&cstr(&token.string), c"menudef") == 0 {
                // start a new menu
                Menu_New(cx, handle);
            }
        }
        trap_PC_FreeSource(handle);
    }

    pub fn CG_Load_Menu(cx: Cx, p: &mut Option<&[c_char]>) -> qboolean {
        let mut token = COM_ParseExt(p, true);

        if token.to_bytes().first() != Some(&b'{') {
            return qfalse;
        }

        loop {
            token = COM_ParseExt(p, true);

            if Q_stricmp(&token, c"}") == 0 {
                return qtrue;
            }

            if token.is_empty() {
                return qfalse;
            }

            CG_ParseMenu(cx, &token);
        }
    }

    pub fn CG_LoadMenus(mut cx: Cx, menuFile: &CStr) {
        let mut f: fileHandle_t = 0;

        let start = trap_Milliseconds();

        let mut len = trap_FS_FOpenFile(menuFile, Some(&mut f), FS_READ);
        if f == 0 {
            trap_Error(&va!(c"^3menu file not found: %s, using default\n", menuFile));
            len = trap_FS_FOpenFile(c"ui/hud.txt", Some(&mut f), FS_READ);
            if f == 0 {
                trap_Error(&va!(c"^1default menu file not found: ui/hud.txt, unable to continue!\n", menuFile,));
            }
        }

        if len >= MAX_MENUDEFFILE as c_int {
            trap_Error(&va!(
                c"^1menu file too large: %s is %i, max allowed is %i",
                menuFile,
                len,
                MAX_MENUDEFFILE as c_int,
            ));
            trap_FS_FCloseFile(f);
            return;
        }

        trap_FS_Read(&mut cx.CG_LoadMenus_buf[..len as usize], f);
        cx.CG_LoadMenus_buf[len as usize] = 0;
        trap_FS_FCloseFile(f);

        COM_Compress(&mut cx.CG_LoadMenus_buf);

        Menu_Reset(cx);

        // the file's text, which the parse cursor walks
        let text: Vec<c_char> = cx.CG_LoadMenus_buf[..=len as usize].to_vec();
        let mut p: Option<&[c_char]> = Some(&text);

        loop {
            let token = COM_ParseExt(&mut p, true);
            if token.is_empty() || token.to_bytes()[0] == b'}' {
                break;
            }

            //if ( Q_stricmp( token, "{" ) ) {
            //	Com_Printf( "Missing { in menu file\n" );
            //	break;
            //}

            //if ( menuCount == MAX_MENUS ) {
            //	Com_Printf( "Too many menus!\n" );
            //	break;
            //}

            if Q_stricmp(&token, c"}") == 0 {
                break;
            }

            if Q_stricmp(&token, c"loadmenu") == 0 {
                if CG_Load_Menu(cx, &mut p) != 0 {
                    continue;
                } else {
                    break;
                }
            }
        }

        com_printf!(c"UI menu load time = %d milli seconds\n", trap_Milliseconds().wrapping_sub(start));
    }

    pub fn CG_FeederCount(cx: Cx, feederID: f32) -> c_int {
        let mut count = 0;
        if feederID == FEEDER_REDTEAM_LIST as f32 {
            for i in 0..cx.cg.numScores.max(0) as usize {
                if cx.cg.scores[i].team == TEAM_RED {
                    count += 1;
                }
            }
        } else if feederID == FEEDER_BLUETEAM_LIST as f32 {
            for i in 0..cx.cg.numScores.max(0) as usize {
                if cx.cg.scores[i].team == TEAM_BLUE {
                    count += 1;
                }
            }
        } else if feederID == FEEDER_SCOREBOARD as f32 {
            return cx.cg.numScores;
        }
        count
    }

    pub fn CG_SetScoreSelection(mut cx: Cx, menu: Option<MenuRef>) {
        let clientNum = cx.cg.snap().ps.clientNum;
        let mut red = 0;
        let mut blue = 0;
        for i in 0..cx.cg.numScores.max(0) {
            if cx.cg.scores[i as usize].team == TEAM_RED {
                red += 1;
            } else if cx.cg.scores[i as usize].team == TEAM_BLUE {
                blue += 1;
            }
            if clientNum == cx.cg.scores[i as usize].client {
                cx.cg.selectedScore = i;
            }
        }

        let Some(menu) = menu else {
            // just interested in setting the selected score
            return;
        };

        if cx.cgs.gametype >= GT_TEAM {
            let mut feeder = FEEDER_REDTEAM_LIST as c_int;
            let mut i = red;
            if cx.cg.scores[cx.cg.selectedScore as usize].team == TEAM_BLUE {
                feeder = FEEDER_BLUETEAM_LIST as c_int;
                i = blue;
            }
            Menu_SetFeederSelection(cx, Some(menu), feeder, i, None);
        } else {
            let selectedScore = cx.cg.selectedScore;
            Menu_SetFeederSelection(cx, Some(menu), FEEDER_SCOREBOARD as c_int, selectedScore, None);
        }
    }

    // FIXME: might need to cache this info
    /// The client (a cgs.clientinfo number) and the cg.scores slot of the
    /// index'th row of the team's list
    fn CG_InfoFromScoreIndex(cx: Cx, index: c_int, team: c_int) -> (usize, c_int) {
        if cx.cgs.gametype >= GT_TEAM {
            let mut count = 0;
            for i in 0..cx.cg.numScores.max(0) {
                if cx.cg.scores[i as usize].team as c_int == team {
                    if count == index {
                        return (cx.cg.scores[i as usize].client as usize, i);
                    }
                    count += 1;
                }
            }
        }
        (cx.cg.scores[index as usize].client as usize, index)
    }

    /// CG_FeederItemText: the text, and (column 0 and 1) the icon `handle`
    pub fn CG_FeederItemText(cx: Cx, feederID: f32, index: c_int, column: c_int, handle: &mut qhandle_t) -> CString {
        let mut team: c_int = -1;

        *handle = -1;

        if feederID == FEEDER_REDTEAM_LIST as f32 {
            team = TEAM_RED as c_int;
        } else if feederID == FEEDER_BLUETEAM_LIST as f32 {
            team = TEAM_BLUE as c_int;
        }

        let (client, scoreIndex) = CG_InfoFromScoreIndex(cx, index, team);
        let sp = cx.cg.scores[scoreIndex as usize];
        let info = cx.cgs.clientinfo[client];

        if info.infoValid != 0 {
            match column {
                0 => {
                    let flag = |pw: powerup_t| info.powerups & (1 << pw) != 0;
                    let icon = |pw: powerup_t| match BG_FindItemForPowerup(pw) {
                        Some(item) => cx.cg_items[item].icon,
                        None => 0,
                    };
                    if flag(PW_NEUTRALFLAG) {
                        *handle = icon(PW_NEUTRALFLAG);
                    } else if flag(PW_REDFLAG) {
                        *handle = icon(PW_REDFLAG);
                    } else if flag(PW_BLUEFLAG) {
                        *handle = icon(PW_BLUEFLAG);
                    } else {
                        if info.botSkill > 0 && info.botSkill <= 5 {
                            *handle = cx.cgs.media.botSkillShaders[(info.botSkill - 1) as usize];
                        } else if info.handicap < 100 {
                            return va!(c"%i", info.handicap);
                        }
                    }
                }
                1 => {
                    if team == -1 {
                        return CString::default();
                    } else {
                        *handle = CG_StatusHandle(cx, info.teamTask);
                    }
                }
                2 => {
                    // the shift wraps as x86's (see the module comment)
                    if cx.cg.snap().ps.stats[STAT_CLIENTS_READY as usize] & 1i32.wrapping_shl(sp.client as u32) != 0 {
                        return CString::from(c"Ready");
                    }
                    if team == -1 {
                        if cx.cgs.gametype == GT_TOURNAMENT {
                            return va!(c"%i/%i", info.wins, info.losses);
                        } else if info.infoValid != 0 && info.team == TEAM_SPECTATOR {
                            return CString::from(c"Spectator");
                        } else {
                            return CString::default();
                        }
                    } else {
                        if info.teamLeader != 0 {
                            return CString::from(c"Leader");
                        }
                    }
                }
                3 => return cstr(&info.name).to_owned(),
                4 => return va!(c"%i", info.score),
                5 => return va!(c"%4i", sp.time),
                6 => {
                    if sp.ping == -1 {
                        return CString::from(c"connecting");
                    }
                    return va!(c"%4i", sp.ping);
                }
                _ => {}
            }
        }

        CString::default()
    }

    pub fn CG_FeederSelection(mut cx: Cx, feederID: f32, index: c_int) {
        if cx.cgs.gametype >= GT_TEAM {
            let team = if feederID == FEEDER_REDTEAM_LIST as f32 { TEAM_RED } else { TEAM_BLUE };
            let mut count = 0;
            for i in 0..cx.cg.numScores.max(0) {
                if cx.cg.scores[i as usize].team == team {
                    if index == count {
                        cx.cg.selectedScore = i;
                    }
                    count += 1;
                }
            }
        } else {
            cx.cg.selectedScore = index;
        }
    }

    pub fn CG_Text_PaintWithCursor(
        cx: Cx,
        x: f32,
        y: f32,
        scale: f32,
        color: &vec4_t,
        text: &CStr,
        _cursorPos: c_int,
        _cursor: c_char,
        limit: c_int,
        style: c_int,
    ) {
        CG_Text_Paint(cx, x, y, scale, color, text, 0.0, limit, style);
    }

    pub fn CG_OwnerDrawWidth(cx: Cx, ownerDraw: c_int, scale: f32) -> c_int {
        match ownerDraw {
            CG_GAME_TYPE => {
                let text = CG_GameTypeString(cx);
                CG_Text_Width(cx, text, scale, 0)
            }
            CG_GAME_STATUS => {
                let text = CG_GetGameStatusText(cx);
                CG_Text_Width(cx, &text, scale, 0)
            }
            CG_KILLER => {
                let text = CG_GetKillerText(cx);
                CG_Text_Width(cx, &text, scale, 0)
            }
            CG_RED_NAME => {
                let text = cstr(&cx.cv.cg_redTeamName.string).to_owned();
                CG_Text_Width(cx, &text, scale, 0)
            }
            CG_BLUE_NAME => {
                let text = cstr(&cx.cv.cg_blueTeamName.string).to_owned();
                CG_Text_Width(cx, &text, scale, 0)
            }
            _ => 0,
        }
    }

    /// CG_LoadHudMenu
    pub fn CG_LoadHudMenu(mut cx: Cx) {
        let mut buff = [0 as c_char; 1024];

        // (the callbacks of cgDC are the UiHost methods of CgState; Init_Display: the
        // display context is cx.dc())
        Menu_Reset(cx);

        trap_Cvar_VariableStringBuffer(c"cg_hudFiles", &mut buff);
        let mut hudSet = cstr(&buff);
        if hudSet.to_bytes().is_empty() {
            hudSet = c"ui/hud.txt".to_owned();
        }

        CG_LoadMenus(cx, &hudSet)
    }

    /// CG_AssetCache
    pub fn CG_AssetCache(mut cx: Cx) {
        //if (Assets.textFont == NULL) {
        //  trap_R_RegisterFont("fonts/arial.ttf", 72, &Assets.textFont);
        //}
        //Assets.background = trap_R_RegisterShaderNoMip( ASSET_BACKGROUND );
        //Com_Printf("Menu Size: %i bytes\n", sizeof(Menus));
        cx.dc_mut().Assets.gradientBar = trap_R_RegisterShaderNoMip(asset(ASSET_GRADIENTBAR));
        cx.dc_mut().Assets.fxBasePic = trap_R_RegisterShaderNoMip(asset(ART_FX_BASE));
        cx.dc_mut().Assets.fxPic[0] = trap_R_RegisterShaderNoMip(asset(ART_FX_RED));
        cx.dc_mut().Assets.fxPic[1] = trap_R_RegisterShaderNoMip(asset(ART_FX_YELLOW));
        cx.dc_mut().Assets.fxPic[2] = trap_R_RegisterShaderNoMip(asset(ART_FX_GREEN));
        cx.dc_mut().Assets.fxPic[3] = trap_R_RegisterShaderNoMip(asset(ART_FX_TEAL));
        cx.dc_mut().Assets.fxPic[4] = trap_R_RegisterShaderNoMip(asset(ART_FX_BLUE));
        cx.dc_mut().Assets.fxPic[5] = trap_R_RegisterShaderNoMip(asset(ART_FX_CYAN));
        cx.dc_mut().Assets.fxPic[6] = trap_R_RegisterShaderNoMip(asset(ART_FX_WHITE));
        cx.dc_mut().Assets.scrollBar = trap_R_RegisterShaderNoMip(asset(ASSET_SCROLLBAR));
        cx.dc_mut().Assets.scrollBarArrowDown =
            trap_R_RegisterShaderNoMip(asset(ASSET_SCROLLBAR_ARROWDOWN));
        cx.dc_mut().Assets.scrollBarArrowUp =
            trap_R_RegisterShaderNoMip(asset(ASSET_SCROLLBAR_ARROWUP));
        cx.dc_mut().Assets.scrollBarArrowLeft =
            trap_R_RegisterShaderNoMip(asset(ASSET_SCROLLBAR_ARROWLEFT));
        cx.dc_mut().Assets.scrollBarArrowRight =
            trap_R_RegisterShaderNoMip(asset(ASSET_SCROLLBAR_ARROWRIGHT));
        cx.dc_mut().Assets.scrollBarThumb = trap_R_RegisterShaderNoMip(asset(ASSET_SCROLL_THUMB));
        cx.dc_mut().Assets.sliderBar = trap_R_RegisterShaderNoMip(asset(ASSET_SLIDER_BAR));
        cx.dc_mut().Assets.sliderThumb = trap_R_RegisterShaderNoMip(asset(ASSET_SLIDER_THUMB));
    }
}

#[cfg(missionpack)]
/// ui_shared's host: the C's cgDC callbacks (set in CG_LoadHudMenu) are these
/// methods, on the state itself, so they need no way back into it.
impl UiHost for CgState {
    fn sh(&mut self) -> &mut UiShared {
        self.ui()
    }

    fn registerShaderNoMip(&mut self, p: &CStr) -> qhandle_t {
        trap_R_RegisterShaderNoMip(p)
    }
    fn setColor(&mut self, v: Option<&vec4_t>) {
        trap_R_SetColor(v)
    }
    fn drawHandlePic(&mut self, x: f32, y: f32, w: f32, h: f32, asset: qhandle_t) {
        CG_DrawPic(self, x, y, w, h, asset)
    }
    fn drawStretchPic(&mut self, x: f32, y: f32, w: f32, h: f32, s1: f32, t1: f32, s2: f32, t2: f32, hShader: qhandle_t) {
        trap_R_DrawStretchPic(x, y, w, h, s1, t1, s2, t2, hShader)
    }
    fn drawText(
        &mut self,
        x: f32,
        y: f32,
        scale: f32,
        color: &vec4_t,
        text: &CStr,
        adjust: f32,
        limit: c_int,
        style: c_int,
    ) {
        CG_Text_Paint(self, x, y, scale, color, text, adjust, limit, style)
    }
    fn textWidth(&mut self, text: &CStr, scale: f32, limit: c_int) -> c_int {
        CG_Text_Width(self, text, scale, limit)
    }
    fn textHeight(&mut self, text: &CStr, scale: f32, limit: c_int) -> c_int {
        CG_Text_Height(self, text, scale, limit)
    }
    fn registerModel(&mut self, p: &CStr) -> qhandle_t {
        trap_R_RegisterModel(p)
    }
    fn modelBounds(&mut self, model: qhandle_t, min: &mut vec3_t, max: &mut vec3_t) {
        trap_R_ModelBounds(model, min, max)
    }
    fn fillRect(&mut self, x: f32, y: f32, w: f32, h: f32, color: &vec4_t) {
        CG_FillRect(self, x, y, w, h, color)
    }
    fn drawRect(&mut self, x: f32, y: f32, w: f32, h: f32, size: f32, color: &vec4_t) {
        CG_DrawRect(self, x, y, w, h, size, color)
    }
    fn drawSides(&mut self, x: f32, y: f32, w: f32, h: f32, size: f32) {
        CG_DrawSides(self, x, y, w, h, size)
    }
    fn drawTopBottom(&mut self, x: f32, y: f32, w: f32, h: f32, size: f32) {
        CG_DrawTopBottom(self, x, y, w, h, size)
    }
    fn clearScene(&mut self) {
        trap_R_ClearScene()
    }
    fn addRefEntityToScene(&mut self, re: &refEntity_t) {
        trap_R_AddRefEntityToScene(re)
    }
    fn renderScene(&mut self, fd: &refdef_t) {
        trap_R_RenderScene(fd)
    }
    fn registerFont(&mut self, pFontname: &CStr, pointSize: c_int, font: &mut fontInfo_t) {
        trap_R_RegisterFont(pFontname, pointSize, font)
    }
    fn ownerDrawItem(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text_x: f32,
        text_y: f32,
        ownerDraw: c_int,
        ownerDrawFlags: c_int,
        align: c_int,
        special: f32,
        scale: f32,
        color: &vec4_t,
        shader: qhandle_t,
        textStyle: c_int,
    ) {
        // (the C's color is ui_shared's local, which the owner-draws may change)
        let mut color = *color;
        CG_OwnerDraw(
            self,
            x,
            y,
            w,
            h,
            text_x,
            text_y,
            ownerDraw,
            ownerDrawFlags,
            align,
            special,
            scale,
            &mut color,
            shader,
            textStyle,
        )
    }
    fn getValue(&mut self, ownerDraw: c_int) -> f32 {
        CG_GetValue(self, ownerDraw)
    }
    fn ownerDrawVisible(&mut self, flags: c_int) -> qboolean {
        CG_OwnerDrawVisible(self, flags)
    }
    // CG_RunMenuScript is empty in the C
    fn runScript(&mut self, _p: &mut Option<&[c_char]>) {}
    fn getTeamColor(&mut self, color: &mut vec4_t) {
        CG_GetTeamColor(self, color)
    }
    fn getCVarString(&mut self, cvar: &CStr, buffer: &mut [c_char]) {
        trap_Cvar_VariableStringBuffer(cvar, buffer)
    }
    fn getCVarValue(&mut self, cvar: &CStr) -> f32 {
        let mut buff = [0 as c_char; 128];
        trap_Cvar_VariableStringBuffer(cvar, &mut buff);
        atof(&cstr(&buff)) as f32
    }
    fn setCVar(&mut self, cvar: &CStr, value: &CStr) {
        trap_Cvar_Set(cvar, value)
    }
    fn drawTextWithCursor(
        &mut self,
        x: f32,
        y: f32,
        scale: f32,
        color: &vec4_t,
        text: &CStr,
        cursorPos: c_int,
        cursor: c_char,
        limit: c_int,
        style: c_int,
    ) {
        mp::CG_Text_PaintWithCursor(self, x, y, scale, color, text, cursorPos, cursor, limit, style)
    }
    // (cgDC.setOverstrikeMode, getOverstrikeMode, keynumToStringBuf, getBindingBuf, setBinding,
    // executeText and Pause are not set in the C: nothing is called)
    fn setOverstrikeMode(&mut self, _b: qboolean) {}
    fn getOverstrikeMode(&mut self) -> qboolean {
        qfalse
    }
    fn startLocalSound(&mut self, sfx: sfxHandle_t, channelNum: c_int) {
        trap_S_StartLocalSound(sfx, channelNum)
    }
    fn ownerDrawHandleKey(&mut self, _ownerDraw: c_int, _flags: c_int, _special: &mut f32, _key: c_int) -> qboolean {
        qfalse
    }
    fn feederCount(&mut self, feederID: f32) -> c_int {
        mp::CG_FeederCount(self, feederID)
    }
    fn feederItemText(&mut self, feederID: f32, index: c_int, column: c_int, handle: &mut qhandle_t) -> CString {
        mp::CG_FeederItemText(self, feederID, index, column, handle)
    }
    fn feederItemImage(&mut self, _feederID: f32, _index: c_int) -> qhandle_t {
        0
    }
    fn feederSelection(&mut self, feederID: f32, index: c_int) {
        mp::CG_FeederSelection(self, feederID, index)
    }
    fn keynumToStringBuf(&mut self, _keynum: c_int, _buf: &mut [c_char]) {}
    fn has_getBindingBuf(&self) -> bool {
        false
    }
    fn getBindingBuf(&mut self, _keynum: c_int, _buf: &mut [c_char]) {}
    fn setBinding(&mut self, _keynum: c_int, _binding: &CStr) {}
    fn executeText(&mut self, _exec_when: c_int, _text: &CStr) {}
    fn Error(&mut self, level: c_int, error: &CStr) -> ! {
        Com_Error(level, error)
    }
    fn Print(&mut self, msg: &CStr) {
        Com_Printf(msg)
    }
    fn Pause(&mut self, _b: qboolean) {}
    fn ownerDrawWidth(&mut self, ownerDraw: c_int, scale: f32) -> c_int {
        mp::CG_OwnerDrawWidth(self, ownerDraw, scale)
    }
    fn registerSound(&mut self, name: &CStr, compressed: qboolean) -> sfxHandle_t {
        trap_S_RegisterSound(name, compressed != 0)
    }
    fn startBackgroundTrack(&mut self, intro: &CStr, loop_: &CStr) {
        trap_S_StartBackgroundTrack(intro, loop_)
    }
    fn stopBackgroundTrack(&mut self) {
        trap_S_StopBackgroundTrack()
    }
    fn playCinematic(&mut self, name: &CStr, x: f32, y: f32, w: f32, h: f32) -> c_int {
        trap_CIN_PlayCinematic(name, c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h), CIN_loop as c_int)
    }
    fn stopCinematic(&mut self, handle: c_int) {
        trap_CIN_StopCinematic(handle);
    }
    fn drawCinematic(&mut self, handle: c_int, x: f32, y: f32, w: f32, h: f32) {
        trap_CIN_SetExtents(handle, c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h));
        trap_CIN_DrawCinematic(handle);
    }
    fn runCinematicFrame(&mut self, handle: c_int) {
        trap_CIN_RunCinematic(handle);
    }

    fn trap_PC_ReadToken(&mut self, handle: c_int, pc_token: &mut pc_token_t) -> c_int {
        trap_PC_ReadToken(handle, pc_token)
    }
    fn trap_PC_SourceFileAndLine(&mut self, handle: c_int, filename: &mut [c_char], line: &mut c_int) -> c_int {
        trap_PC_SourceFileAndLine(handle, filename, line)
    }
}

/// CG_Init: called after every level change or subsystem restart. Will
/// perform callbacks to make the loading info screen update.
pub fn CG_Init(cx: Cx, serverMessageNum: c_int, serverCommandSequence: c_int, clientNum: c_int) {
    // not in id's C: the QVM's rand() seed is 0 whenever the engine loads
    // it; a native module may stay loaded, so start the sequence again
    // (bg_lib.rs)
    srand(0);

    // clear everything
    cx.cgs = q3zero::zeroed();
    cx.cg = q3zero::zeroed();
    for ent in cx.cg_entities.iter_mut() {
        *ent = q3zero::zeroed();
    }
    clear_items_and_weapons(cx);

    cx.cg.clientNum = clientNum;

    cx.cgs.processedSnapshotNum = serverMessageNum;
    cx.cgs.serverCommandSequence = serverCommandSequence;

    // load a few needed things before we do any screen updates
    cx.cgs.media.charsetShader = trap_R_RegisterShader(c"gfx/2d/bigchars");
    cx.cgs.media.whiteShader = trap_R_RegisterShader(c"white");
    cx.cgs.media.charsetProp = trap_R_RegisterShaderNoMip(c"menu/art/font1_prop.tga");
    cx.cgs.media.charsetPropGlow = trap_R_RegisterShaderNoMip(c"menu/art/font1_prop_glo.tga");
    cx.cgs.media.charsetPropB = trap_R_RegisterShaderNoMip(c"menu/art/font2_prop.tga");

    CG_RegisterCvars(cx);

    CG_InitConsoleCommands();

    cx.cg.weaponSelect = WP_MACHINEGUN as c_int;

    cx.cgs.blueflag = -1;
    cx.cgs.redflag = -1; // For compatibily, default to unset for
    cx.cgs.flagStatus = -1;
    // old servers

    // get the rendering configuration from the client system
    trap_GetGlconfig(&mut cx.cgs.glconfig);
    cx.cgs.screenXScale = cx.cgs.glconfig.vidWidth as f32 / 640.0;
    cx.cgs.screenYScale = cx.cgs.glconfig.vidHeight as f32 / 480.0;

    // get the gamestate from the client system
    trap_GetGameState(&mut cx.cgs.gameState);

    // check version
    let s = CG_ConfigString(cx, CS_GAME_VERSION as c_int);
    let gameVersion = CStr::from_bytes_with_nul(GAME_VERSION).unwrap_or(c"");
    if s.as_c_str() != gameVersion {
        cg_error!(c"Client/Server game mismatch: %s/%s", gameVersion, &s);
    }

    let s = CG_ConfigString(cx, CS_LEVEL_START_TIME as c_int);
    cx.cgs.levelStartTime = atoi(&s);

    CG_ParseServerinfo(cx);

    // load the new map
    CG_LoadingString(cx, c"collision map");

    trap_CM_LoadMap(&cstr(&cx.cgs.mapname).to_owned());

    #[cfg(missionpack)]
    String_Init(cx);

    cx.cg.loading = qtrue; // force players to load instead of defer

    CG_LoadingString(cx, c"sounds");

    CG_RegisterSounds(cx);

    CG_LoadingString(cx, c"graphics");

    CG_RegisterGraphics(cx);

    CG_LoadingString(cx, c"clients");

    CG_RegisterClients(cx); // if low on memory, some clients will be deferred

    #[cfg(missionpack)]
    {
        CG_AssetCache(cx);
        CG_LoadHudMenu(cx); // load new hud stuff
    }

    cx.cg.loading = qfalse; // future players will be deferred

    CG_InitLocalEntities(cx);

    CG_InitMarkPolys(cx);

    // remove the last loading update
    cx.cg.infoScreenText[0] = 0;

    // Make sure we have update values (scores)
    CG_SetConfigValues(cx);

    CG_StartMusic(cx);

    CG_LoadingString(cx, c"");

    #[cfg(missionpack)]
    CG_InitTeamChat(cx);

    CG_ShaderStateChanged(cx);

    trap_S_ClearLoopingSounds(true);
}

/// CG_Shutdown: called before every level change or subsystem restart
pub fn CG_Shutdown() {
    // some mods may need to do cleanup work here,
    // like closing files or archiving session data
}

// CG_EventHandling
//  type 0 - no event handling
//       1 - team menu
//       2 - hud editor
#[cfg(not(missionpack))]
pub fn CG_EventHandling(_cx: Cx, _type_: c_int) {}

#[cfg(not(missionpack))]
pub fn CG_KeyEvent(_cx: Cx, _key: c_int, _down: qboolean) {}

#[cfg(not(missionpack))]
pub fn CG_MouseEvent(_cx: Cx, _x: c_int, _y: c_int) {}
