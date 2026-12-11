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
        unsafe { CG_Init(Cx::entry(), serverMessageNum, serverCommandSequence, clientNum) }
    }
    fn Shutdown(&self) {
        // vmMain took the entry for every command
        let _ = unsafe { Cx::entry() };
        unsafe { CG_Shutdown() }
    }
    fn ConsoleCommand(&self) -> bool {
        unsafe { CG_ConsoleCommand(Cx::entry()) != 0 }
    }
    fn DrawActiveFrame(&self, serverTime: c_int, stereoView: stereoFrame_t, demoPlayback: bool) {
        unsafe { CG_DrawActiveFrame(Cx::entry(), serverTime, stereoView, demoPlayback as qboolean) }
    }
    fn CrosshairPlayer(&self) -> c_int {
        unsafe { CG_CrosshairPlayer(Cx::entry()) }
    }
    fn LastAttacker(&self) -> c_int {
        unsafe { CG_LastAttacker(Cx::entry()) }
    }
    fn KeyEvent(&self, key: c_int, down: bool) {
        unsafe { CG_KeyEvent(Cx::entry(), key, down as qboolean) }
    }
    fn MouseEvent(&self, dx: c_int, dy: c_int) {
        #[cfg_attr(not(missionpack), allow(unused_mut))]
        let mut cx = unsafe { Cx::entry() };
        #[cfg(missionpack)]
        {
            cx.cgDC.cursorx = cx.cgs.cursorX;
            cx.cgDC.cursory = cx.cgs.cursorY;
        }
        unsafe { CG_MouseEvent(cx, dx, dy) }
    }
    fn EventHandling(&self, type_: c_int) {
        unsafe { CG_EventHandling(Cx::entry(), type_) }
    }
}

/// How the engine enters the module (q3platform's native_module!)
pub const ENTRY: ModuleEntry =
    ModuleEntry::Cgame { set_imports: super::cg_syscalls::set_imports, exports: &CgameModule };

macro_rules! vm_cvars {
    ($($(#[$m:meta])* $name:ident),* $(,)?) => {
        /// The module's vmCvar_ts, in CgState (cx.cv)
        pub struct CgCvars {
            $(
                $(#[$m])*
                pub $name: vmCvar_t,
            )*
        }
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct cvarTable_t {
    /// the vmCvar_t's offset in CgCvars
    vmCvar: usize,
    cvarName: *const c_char,
    defaultString: *const c_char,
    cvarFlags: c_int,
}

macro_rules! cv {
    ($v:ident, $name:literal, $def:expr, $flags:expr) => {
        cvarTable_t {
            vmCvar: std::mem::offset_of!(CgCvars, $v),
            cvarName: c!($name),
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
    cv!(cg_ignore, "cg_ignore", c!("0"), 0), // used for debugging
    cv!(cg_autoswitch, "cg_autoswitch", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawGun, "cg_drawGun", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_zoomFov, "cg_zoomfov", c!("22.5"), CVAR_ARCHIVE as c_int),
    cv!(cg_fov, "cg_fov", c!("90"), CVAR_ARCHIVE as c_int),
    cv!(cg_viewsize, "cg_viewsize", c!("100"), CVAR_ARCHIVE as c_int),
    cv!(cg_stereoSeparation, "cg_stereoSeparation", c!("0.4"), CVAR_ARCHIVE as c_int),
    cv!(cg_shadows, "cg_shadows", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_gibs, "cg_gibs", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_draw2D, "cg_draw2D", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawStatus, "cg_drawStatus", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawTimer, "cg_drawTimer", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawFPS, "cg_drawFPS", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawSnapshot, "cg_drawSnapshot", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_draw3dIcons, "cg_draw3dIcons", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawIcons, "cg_drawIcons", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawAmmoWarning, "cg_drawAmmoWarning", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawAttacker, "cg_drawAttacker", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawCrosshair, "cg_drawCrosshair", c!("4"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawCrosshairNames, "cg_drawCrosshairNames", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawRewards, "cg_drawRewards", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_crosshairSize, "cg_crosshairSize", c!("24"), CVAR_ARCHIVE as c_int),
    cv!(cg_crosshairHealth, "cg_crosshairHealth", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_crosshairX, "cg_crosshairX", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_crosshairY, "cg_crosshairY", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_brassTime, "cg_brassTime", c!("2500"), CVAR_ARCHIVE as c_int),
    cv!(cg_simpleItems, "cg_simpleItems", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_addMarks, "cg_marks", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_lagometer, "cg_lagometer", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_railTrailTime, "cg_railTrailTime", c!("400"), CVAR_ARCHIVE as c_int),
    cv!(cg_gun_x, "cg_gunX", c!("0"), CVAR_CHEAT as c_int),
    cv!(cg_gun_y, "cg_gunY", c!("0"), CVAR_CHEAT as c_int),
    cv!(cg_gun_z, "cg_gunZ", c!("0"), CVAR_CHEAT as c_int),
    cv!(cg_centertime, "cg_centertime", c!("3"), CVAR_CHEAT as c_int),
    cv!(cg_runpitch, "cg_runpitch", c!("0.002"), CVAR_ARCHIVE as c_int),
    cv!(cg_runroll, "cg_runroll", c!("0.005"), CVAR_ARCHIVE as c_int),
    cv!(cg_bobup, "cg_bobup", c!("0.005"), CVAR_CHEAT as c_int),
    cv!(cg_bobpitch, "cg_bobpitch", c!("0.002"), CVAR_ARCHIVE as c_int),
    cv!(cg_bobroll, "cg_bobroll", c!("0.002"), CVAR_ARCHIVE as c_int),
    cv!(cg_swingSpeed, "cg_swingSpeed", c!("0.3"), CVAR_CHEAT as c_int),
    cv!(cg_animSpeed, "cg_animspeed", c!("1"), CVAR_CHEAT as c_int),
    cv!(cg_debugAnim, "cg_debuganim", c!("0"), CVAR_CHEAT as c_int),
    cv!(cg_debugPosition, "cg_debugposition", c!("0"), CVAR_CHEAT as c_int),
    cv!(cg_debugEvents, "cg_debugevents", c!("0"), CVAR_CHEAT as c_int),
    cv!(cg_errorDecay, "cg_errordecay", c!("100"), 0),
    cv!(cg_nopredict, "cg_nopredict", c!("0"), 0),
    cv!(cg_noPlayerAnims, "cg_noplayeranims", c!("0"), CVAR_CHEAT as c_int),
    cv!(cg_showmiss, "cg_showmiss", c!("0"), 0),
    cv!(cg_footsteps, "cg_footsteps", c!("1"), CVAR_CHEAT as c_int),
    cv!(cg_tracerChance, "cg_tracerchance", c!("0.4"), CVAR_CHEAT as c_int),
    cv!(cg_tracerWidth, "cg_tracerwidth", c!("1"), CVAR_CHEAT as c_int),
    cv!(cg_tracerLength, "cg_tracerlength", c!("100"), CVAR_CHEAT as c_int),
    cv!(cg_thirdPersonRange, "cg_thirdPersonRange", c!("40"), CVAR_CHEAT as c_int),
    cv!(cg_thirdPersonAngle, "cg_thirdPersonAngle", c!("0"), CVAR_CHEAT as c_int),
    cv!(cg_thirdPerson, "cg_thirdPerson", c!("0"), 0),
    cv!(cg_teamChatTime, "cg_teamChatTime", c!("3000"), CVAR_ARCHIVE as c_int),
    cv!(cg_teamChatHeight, "cg_teamChatHeight", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_forceModel, "cg_forceModel", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_predictItems, "cg_predictItems", c!("1"), CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)]
    cv!(cg_deferPlayers, "cg_deferPlayers", c!("0"), CVAR_ARCHIVE as c_int),
    #[cfg(not(missionpack))]
    cv!(cg_deferPlayers, "cg_deferPlayers", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_drawTeamOverlay, "cg_drawTeamOverlay", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_teamOverlayUserinfo, "teamoverlay", c!("0"), CVAR_ROM as c_int | CVAR_USERINFO as c_int),
    cv!(cg_stats, "cg_stats", c!("0"), 0),
    cv!(cg_drawFriend, "cg_drawFriend", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_teamChatsOnly, "cg_teamChatsOnly", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_noVoiceChats, "cg_noVoiceChats", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_noVoiceText, "cg_noVoiceText", c!("0"), CVAR_ARCHIVE as c_int),
    // the following variables are created in other parts of the system,
    // but we also reference them here
    cv!(cg_buildScript, "com_buildScript", c!("0"), 0), // force loading of all possible data amd error on failures
    cv!(cg_paused, "cl_paused", c!("0"), CVAR_ROM as c_int),
    cv!(cg_blood, "com_blood", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_synchronousClients, "g_synchronousClients", c!("0"), 0), // communicated by systeminfo
    #[cfg(missionpack)]
    cv!(
        cg_redTeamName,
        "g_redteam",
        DEFAULT_REDTEAM_NAME.as_ptr() as *const c_char,
        CVAR_ARCHIVE as c_int | CVAR_SERVERINFO as c_int | CVAR_USERINFO as c_int
    ),
    #[cfg(missionpack)]
    cv!(
        cg_blueTeamName,
        "g_blueteam",
        DEFAULT_BLUETEAM_NAME.as_ptr() as *const c_char,
        CVAR_ARCHIVE as c_int | CVAR_SERVERINFO as c_int | CVAR_USERINFO as c_int
    ),
    #[cfg(missionpack)]
    cv!(cg_currentSelectedPlayer, "cg_currentSelectedPlayer", c!("0"), CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)]
    cv!(cg_currentSelectedPlayerName, "cg_currentSelectedPlayerName", c!(""), CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)]
    cv!(cg_singlePlayer, "ui_singlePlayerActive", c!("0"), CVAR_USERINFO as c_int),
    #[cfg(missionpack)]
    cv!(cg_enableDust, "g_enableDust", c!("0"), CVAR_SERVERINFO as c_int),
    #[cfg(missionpack)]
    cv!(cg_enableBreath, "g_enableBreath", c!("0"), CVAR_SERVERINFO as c_int),
    #[cfg(missionpack)]
    cv!(cg_singlePlayerActive, "ui_singlePlayerActive", c!("0"), CVAR_USERINFO as c_int),
    #[cfg(missionpack)]
    cv!(cg_recordSPDemo, "ui_recordSPDemo", c!("0"), CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)]
    cv!(cg_recordSPDemoName, "ui_recordSPDemoName", c!(""), CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)]
    cv!(cg_obeliskRespawnDelay, "g_obeliskRespawnDelay", c!("10"), CVAR_SERVERINFO as c_int),
    #[cfg(missionpack)]
    cv!(cg_hudFiles, "cg_hudFiles", c!("ui/hud.txt"), CVAR_ARCHIVE as c_int),
    cv!(cg_cameraOrbit, "cg_cameraOrbit", c!("0"), CVAR_CHEAT as c_int),
    cv!(cg_cameraOrbitDelay, "cg_cameraOrbitDelay", c!("50"), CVAR_ARCHIVE as c_int),
    cv!(cg_timescaleFadeEnd, "cg_timescaleFadeEnd", c!("1"), 0),
    cv!(cg_timescaleFadeSpeed, "cg_timescaleFadeSpeed", c!("0"), 0),
    cv!(cg_timescale, "timescale", c!("1"), 0),
    cv!(cg_scorePlum, "cg_scorePlums", c!("1"), CVAR_USERINFO as c_int | CVAR_ARCHIVE as c_int),
    cv!(cg_smoothClients, "cg_smoothClients", c!("0"), CVAR_USERINFO as c_int | CVAR_ARCHIVE as c_int),
    cv!(cg_cameraMode, "com_cameraMode", c!("0"), CVAR_CHEAT as c_int),
    cv!(pmove_fixed, "pmove_fixed", c!("0"), 0),
    cv!(pmove_msec, "pmove_msec", c!("8"), 0),
    cv!(cg_noTaunt, "cg_noTaunt", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_noProjectileTrail, "cg_noProjectileTrail", c!("0"), CVAR_ARCHIVE as c_int),
    cv!(cg_smallFont, "ui_smallFont", c!("0.25"), CVAR_ARCHIVE as c_int),
    cv!(cg_bigFont, "ui_bigFont", c!("0.4"), CVAR_ARCHIVE as c_int),
    cv!(cg_oldRail, "cg_oldRail", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_oldRocket, "cg_oldRocket", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_oldPlasma, "cg_oldPlasma", c!("1"), CVAR_ARCHIVE as c_int),
    cv!(cg_trueLightning, "cg_trueLightning", c!("0.0"), CVAR_ARCHIVE as c_int),
    //	{ &cg_pmove_fixed, "cg_pmove_fixed", "0", CVAR_USERINFO | CVAR_ARCHIVE }
];

/// The vmCvar_t of a cvarTable entry
unsafe fn cvar_of(mut cx: Cx, cv: &cvarTable_t) -> *mut vmCvar_t {
    (addr_of_mut!(cx.cv) as *mut u8).add(cv.vmCvar) as *mut vmCvar_t
}

/// CG_RegisterCvars
pub unsafe extern "C-unwind" fn CG_RegisterCvars(mut cx: Cx) {
    let mut var = [0 as c_char; MAX_TOKEN_CHARS as usize];

    for cv in cvarTable.iter() {
        trap_Cvar_Register(Some(&mut *cvar_of(cx, cv)), cstr(cv.cvarName), cstr(cv.defaultString), cv.cvarFlags);
    }

    // see if we are also running the server on this machine
    trap_Cvar_VariableStringBuffer(c"sv_running", &mut var);
    cx.cgs.localServer = atoi(var.as_ptr()) as qboolean;

    cx.forceModelModificationCount = cx.cv.cg_forceModel.modificationCount;

    let flags = CVAR_USERINFO as c_int | CVAR_ARCHIVE as c_int;
    trap_Cvar_Register(None, c"model", cstr(DEFAULT_MODEL.as_ptr() as *const c_char), flags);
    trap_Cvar_Register(None, c"headmodel", cstr(DEFAULT_MODEL.as_ptr() as *const c_char), flags);
    trap_Cvar_Register(None, c"team_model", cstr(DEFAULT_TEAM_MODEL.as_ptr() as *const c_char), flags);
    trap_Cvar_Register(None, c"team_headmodel", cstr(DEFAULT_TEAM_HEAD.as_ptr() as *const c_char), flags);
}

/// CG_ForceModelChange
unsafe fn CG_ForceModelChange(cx: Cx) {
    for i in 0..MAX_CLIENTS as c_int {
        let clientInfo = CG_ConfigString(cx, CS_PLAYERS as c_int + i);
        if *clientInfo == 0 {
            continue;
        }
        CG_NewClientInfo(cx, i);
    }
}

/// CG_UpdateCvars
pub unsafe extern "C-unwind" fn CG_UpdateCvars(mut cx: Cx) {
    for cv in cvarTable.iter() {
        trap_Cvar_Update(&mut *cvar_of(cx, cv));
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

pub unsafe extern "C-unwind" fn CG_CrosshairPlayer(cx: Cx) -> c_int {
    if cx.cg.time > cx.cg.crosshairClientTime.wrapping_add(1000) {
        return -1;
    }
    cx.cg.crosshairClientNum
}

pub unsafe extern "C-unwind" fn CG_LastAttacker(cx: Cx) -> c_int {
    if cx.cg.attackerTime == 0 {
        return -1;
    }
    cx.cg.snap().ps.persistant[PERS_ATTACKER as usize]
}

/// CG_Printf (cg_printf!)
pub unsafe fn CG_Printf_fmt(f: Fmt) {
    let mut text = [0 as c_char; 1024];

    f(text.as_mut_ptr(), text.len());

    trap_Print(cstr(text.as_ptr()));
}

/// CG_Error (cg_error!)
pub unsafe fn CG_Error_fmt(f: Fmt) {
    let mut text = [0 as c_char; 1024];

    f(text.as_mut_ptr(), text.len());

    trap_Error(cstr(text.as_ptr()));
}

// #ifndef CGAME_HARD_LINKED
// this is only here so the functions in q_shared.c and bg_*.c can link (FIXME)

/// Com_Error (com_error!, the module's): does not return (trap_Error
/// leaves vmMain)
pub unsafe fn Com_Error_fmt(_level: c_int, f: Fmt) -> ! {
    let mut text = [0 as c_char; 1024];

    f(text.as_mut_ptr(), text.len());

    cg_error!(c!("%s"), text.as_ptr());
    std::process::abort()
}

/// Com_Printf (com_printf!, the module's)
pub unsafe fn Com_Printf_fmt(f: Fmt) {
    let mut text = [0 as c_char; 1024];

    f(text.as_mut_ptr(), text.len());

    cg_printf!(c!("%s"), text.as_ptr());
}

/// cgDC.Error and cgDC.Print, the C's Com_Error and Com_Printf, with the
/// message formatted (ui_shared_h.rs)
#[cfg(missionpack)]
unsafe extern "C-unwind" fn Com_Error(level: c_int, msg: *const c_char) {
    com_error!(level, c!("%s"), msg)
}
#[cfg(missionpack)]
unsafe extern "C-unwind" fn Com_Printf(msg: *const c_char) {
    com_printf!(c!("%s"), msg)
}

/// CG_Argv
pub unsafe extern "C-unwind" fn CG_Argv(mut cx: Cx, arg: c_int) -> *const c_char {
    let b = addr_of_mut!(cx.CG_Argv_buffer) as *mut c_char;

    trap_Argv(arg, buf_mut(b as *mut c_char, MAX_STRING_CHARS as c_int));

    b
}

//========================================================================

/// CG_RegisterItemSounds: the server says this item is used on this level
unsafe fn CG_RegisterItemSounds(itemNum: c_int) {
    let mut data = [0 as c_char; MAX_QPATH as usize];

    let item = bg_itemlist.as_ptr().offset(itemNum as isize);

    if !(*item).pickup_sound.is_null() {
        trap_S_RegisterSound(cstr((*item).pickup_sound), false);
    }

    // parse the space seperated precache string for other media
    let mut s = (*item).sounds as *const c_char;
    if s.is_null() || *s == 0 {
        return;
    }

    while *s != 0 {
        let start = s;
        while *s != 0 && *s != b' ' as c_char {
            s = s.add(1);
        }

        let len = s.offset_from(start) as c_int;
        if len >= MAX_QPATH as c_int || len < 5 {
            cg_error!(c!("PrecacheItem: %s has bad precache string"), (*item).classname);
            return;
        }
        std::ptr::copy_nonoverlapping(start, data.as_mut_ptr(), len as usize);
        data[len as usize] = 0;
        if *s != 0 {
            s = s.add(1);
        }

        if strcmp(data.as_ptr().offset(len as isize - 3), c!("wav")) == 0 {
            trap_S_RegisterSound(cstr(data.as_ptr()), false);
        }
    }
}

/// CG_RegisterSounds: called during a precache command
unsafe fn CG_RegisterSounds(mut cx: Cx) {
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
        let steps: [(footstep_t, *const c_char); 7] = [
            (FOOTSTEP_NORMAL, c!("sound/player/footsteps/step%i.wav")),
            (FOOTSTEP_BOOT, c!("sound/player/footsteps/boot%i.wav")),
            (FOOTSTEP_FLESH, c!("sound/player/footsteps/flesh%i.wav")),
            (FOOTSTEP_MECH, c!("sound/player/footsteps/mech%i.wav")),
            (FOOTSTEP_ENERGY, c!("sound/player/footsteps/energy%i.wav")),
            (FOOTSTEP_SPLASH, c!("sound/player/footsteps/splash%i.wav")),
            (FOOTSTEP_METAL, c!("sound/player/footsteps/clank%i.wav")),
        ];
        for (kind, fmt) in steps {
            com_sprintf!(name.as_mut_ptr(), name.len() as c_int, fmt, i + 1);
            cx.cgs.media.footsteps[kind as usize][i as usize] = trap_S_RegisterSound(cstr(name.as_ptr()), false);
        }
    }

    // only register the items that the server says we need
    // (a strcpy in the C: see the module comment)
    Q_strncpyz(items.as_mut_ptr(), CG_ConfigString(cx, CS_ITEMS as c_int), items.len() as c_int);

    let mut i: c_int = 1;
    while i < bg_numItems {
        //		if ( items[ i ] == '1' || cg_buildScript.integer ) {
        CG_RegisterItemSounds(i);
        //		}
        i += 1;
    }

    for i in 1..MAX_SOUNDS as c_int {
        let soundName = CG_ConfigString(cx, CS_SOUNDS as c_int + i);
        if *soundName == 0 {
            break;
        }
        if *soundName == b'*' as c_char {
            continue; // custom sound
        }
        cx.cgs.gameSounds[i as usize] = trap_S_RegisterSound(cstr(soundName), false);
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

const sb_nums: [&[u8]; 11] = [
    b"gfx/2d/numbers/zero_32b\0",
    b"gfx/2d/numbers/one_32b\0",
    b"gfx/2d/numbers/two_32b\0",
    b"gfx/2d/numbers/three_32b\0",
    b"gfx/2d/numbers/four_32b\0",
    b"gfx/2d/numbers/five_32b\0",
    b"gfx/2d/numbers/six_32b\0",
    b"gfx/2d/numbers/seven_32b\0",
    b"gfx/2d/numbers/eight_32b\0",
    b"gfx/2d/numbers/nine_32b\0",
    b"gfx/2d/numbers/minus_32b\0",
];

/// CG_RegisterGraphics: this function may execute for a couple of minutes
/// with a slow disk.
unsafe fn CG_RegisterGraphics(mut cx: Cx) {
    let mut items = [0 as c_char; MAX_ITEMS as usize + 1];

    // clear any references to old media
    std::ptr::write_bytes(addr_of_mut!(cx.cg.refdef), 0, 1);
    trap_R_ClearScene();

    CG_LoadingString(cx, cx.cgs.mapname.as_ptr());

    trap_R_LoadWorldMap(cstr(cx.cgs.mapname.as_ptr()));

    // precache status bar pics
    CG_LoadingString(cx, c!("game media"));

    for i in 0..11 {
        cx.cgs.media.numberShaders[i] = trap_R_RegisterShader(cstr(sb_nums[i].as_ptr() as *const c_char));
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
            trap_R_RegisterShader(cstr(va!(c!("gfx/2d/crosshair%c"), b'a' as c_int + i)));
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

    std::ptr::write_bytes(addr_of_mut!(cx.cg_items), 0, 1);
    std::ptr::write_bytes(addr_of_mut!(cx.cg_weapons), 0, 1);

    // only register the items that the server says we need
    // (a strcpy in the C: see the module comment)
    Q_strncpyz(items.as_mut_ptr(), CG_ConfigString(cx, CS_ITEMS as c_int), items.len() as c_int);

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

        com_sprintf!(name.as_mut_ptr(), name.len() as c_int, c!("*%i"), i);
        cx.cgs.inlineDrawModel[i as usize] = trap_R_RegisterModel(cstr(name.as_ptr()));
        trap_R_ModelBounds(cx.cgs.inlineDrawModel[i as usize], &mut mins, &mut maxs);
        for j in 0..3 {
            cx.cgs.inlineModelMidpoints[i as usize][j] = mins[j] + 0.5 * (maxs[j] - mins[j]);
        }
        i += 1;
    }

    // register all the server specified models
    for i in 1..MAX_MODELS as c_int {
        let modelName = CG_ConfigString(cx, CS_MODELS as c_int + i);
        if *modelName == 0 {
            break;
        }
        cx.cgs.gameModels[i as usize] = trap_R_RegisterModel(cstr(modelName));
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
pub unsafe extern "C-unwind" fn CG_BuildSpectatorString(mut cx: Cx) {
    cx.cg.spectatorList[0] = 0;
    for i in 0..MAX_CLIENTS as usize {
        if cx.cgs.clientinfo[i].infoValid != 0 && cx.cgs.clientinfo[i].team == TEAM_SPECTATOR {
            Q_strcat(
                cx.cg.spectatorList.as_mut_ptr(),
                cx.cg.spectatorList.len() as c_int,
                va!(c!("%s     "), cx.cgs.clientinfo[i].name.as_ptr()),
            );
        }
    }
    let i = strlen(cx.cg.spectatorList.as_ptr()) as c_int;
    if i != cx.cg.spectatorLen {
        cx.cg.spectatorLen = i;
        cx.cg.spectatorWidth = -1.0;
    }
}

/// CG_RegisterClients
unsafe fn CG_RegisterClients(cx: Cx) {
    CG_LoadingClient(cx, cx.cg.clientNum);
    CG_NewClientInfo(cx, cx.cg.clientNum);

    for i in 0..MAX_CLIENTS as c_int {
        if cx.cg.clientNum == i {
            continue;
        }

        let clientInfo = CG_ConfigString(cx, CS_PLAYERS as c_int + i);
        if *clientInfo == 0 {
            continue;
        }
        CG_LoadingClient(cx, i);
        CG_NewClientInfo(cx, i);
    }
    CG_BuildSpectatorString(cx);
}

//===========================================================================

/// CG_ConfigString
pub unsafe extern "C-unwind" fn CG_ConfigString(cx: Cx, index: c_int) -> *const c_char {
    if index < 0 || index >= MAX_CONFIGSTRINGS as c_int {
        cg_error!(c!("CG_ConfigString: bad index: %i"), index);
    }
    (addr_of!(cx.cgs.gameState.stringData) as *const c_char)
        .offset(*(addr_of!(cx.cgs.gameState.stringOffsets) as *const c_int).offset(index as isize) as isize)
}

//==================================================================

/// CG_StartMusic
pub unsafe extern "C-unwind" fn CG_StartMusic(cx: Cx) {
    let mut parm1 = [0 as c_char; MAX_QPATH as usize];
    let mut parm2 = [0 as c_char; MAX_QPATH as usize];

    // start the background music
    let mut s = CG_ConfigString(cx, CS_MUSIC as c_int) as *mut c_char;
    Q_strncpyz(parm1.as_mut_ptr(), COM_Parse(&mut s), parm1.len() as c_int);
    Q_strncpyz(parm2.as_mut_ptr(), COM_Parse(&mut s), parm2.len() as c_int);

    trap_S_StartBackgroundTrack(cstr(parm1.as_ptr()), cstr(parm2.as_ptr()));
}

#[cfg(missionpack)]
pub use mp::*;

#[cfg(missionpack)]
mod mp {
    use super::*;

    //
    // ==============================
    // new hud stuff ( mission pack )
    // ==============================
    //
    pub unsafe extern "C-unwind" fn CG_Asset_Parse(mut cx: Cx, handle: c_int) -> qboolean {
        let mut token: pc_token_t = std::mem::zeroed();
        let mut tempStr: *const c_char = null();
        let is = |t: &pc_token_t, s: *const c_char| Q_stricmp(t.string.as_ptr(), s) == 0;

        if trap_PC_ReadToken(handle, &mut token) == 0 {
            return qfalse;
        }
        if Q_stricmp(token.string.as_ptr(), c!("{")) != 0 {
            return qfalse;
        }

        loop {
            if trap_PC_ReadToken(handle, &mut token) == 0 {
                return qfalse;
            }

            if is(&token, c!("}")) {
                return qtrue;
            }

            // font
            if is(&token, c!("font")) {
                let mut pointSize: c_int = 0;
                if PC_String_Parse(handle, &mut tempStr) == 0 || PC_Int_Parse(handle, &mut pointSize) == 0 {
                    return qfalse;
                }
                (cx.cgDC.registerFont.unwrap())(tempStr, pointSize, &mut cx.cgDC.Assets.textFont);
                continue;
            }

            // smallFont
            if is(&token, c!("smallFont")) {
                let mut pointSize: c_int = 0;
                if PC_String_Parse(handle, &mut tempStr) == 0 || PC_Int_Parse(handle, &mut pointSize) == 0 {
                    return qfalse;
                }
                (cx.cgDC.registerFont.unwrap())(tempStr, pointSize, &mut cx.cgDC.Assets.smallFont);
                continue;
            }

            // font
            if is(&token, c!("bigfont")) {
                let mut pointSize: c_int = 0;
                if PC_String_Parse(handle, &mut tempStr) == 0 || PC_Int_Parse(handle, &mut pointSize) == 0 {
                    return qfalse;
                }
                (cx.cgDC.registerFont.unwrap())(tempStr, pointSize, &mut cx.cgDC.Assets.bigFont);
                continue;
            }

            // gradientbar
            if is(&token, c!("gradientbar")) {
                if PC_String_Parse(handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cx.cgDC.Assets.gradientBar = trap_R_RegisterShaderNoMip(cstr(tempStr));
                continue;
            }

            // enterMenuSound
            if is(&token, c!("menuEnterSound")) {
                if PC_String_Parse(handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cx.cgDC.Assets.menuEnterSound = trap_S_RegisterSound(cstr(tempStr), false);
                continue;
            }

            // exitMenuSound
            if is(&token, c!("menuExitSound")) {
                if PC_String_Parse(handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cx.cgDC.Assets.menuExitSound = trap_S_RegisterSound(cstr(tempStr), false);
                continue;
            }

            // itemFocusSound
            if is(&token, c!("itemFocusSound")) {
                if PC_String_Parse(handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cx.cgDC.Assets.itemFocusSound = trap_S_RegisterSound(cstr(tempStr), false);
                continue;
            }

            // menuBuzzSound
            if is(&token, c!("menuBuzzSound")) {
                if PC_String_Parse(handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cx.cgDC.Assets.menuBuzzSound = trap_S_RegisterSound(cstr(tempStr), false);
                continue;
            }

            if is(&token, c!("cursor")) {
                if PC_String_Parse(handle, &mut cx.cgDC.Assets.cursorStr) == 0 {
                    return qfalse;
                }
                cx.cgDC.Assets.cursor = trap_R_RegisterShaderNoMip(cstr(cx.cgDC.Assets.cursorStr));
                continue;
            }

            if is(&token, c!("fadeClamp")) {
                if PC_Float_Parse(handle, &mut cx.cgDC.Assets.fadeClamp) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c!("fadeCycle")) {
                if PC_Int_Parse(handle, &mut cx.cgDC.Assets.fadeCycle) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c!("fadeAmount")) {
                if PC_Float_Parse(handle, &mut cx.cgDC.Assets.fadeAmount) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c!("shadowX")) {
                if PC_Float_Parse(handle, &mut cx.cgDC.Assets.shadowX) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c!("shadowY")) {
                if PC_Float_Parse(handle, &mut cx.cgDC.Assets.shadowY) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c!("shadowColor")) {
                if PC_Color_Parse(handle, &mut cx.cgDC.Assets.shadowColor) == 0 {
                    return qfalse;
                }
                cx.cgDC.Assets.shadowFadeClamp = cx.cgDC.Assets.shadowColor[3];
                continue;
            }
        }
    }

    pub unsafe extern "C-unwind" fn CG_ParseMenu(cx: Cx, menuFile: *const c_char) {
        let mut token: pc_token_t = std::mem::zeroed();

        let mut handle = trap_PC_LoadSource(cstr(menuFile));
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

            if Q_stricmp(token.string.as_ptr(), c!("assetGlobalDef")) == 0 {
                if CG_Asset_Parse(cx, handle) != 0 {
                    continue;
                } else {
                    break;
                }
            }

            if Q_stricmp(token.string.as_ptr(), c!("menudef")) == 0 {
                // start a new menu
                Menu_New(handle);
            }
        }
        trap_PC_FreeSource(handle);
    }

    pub unsafe extern "C-unwind" fn CG_Load_Menu(cx: Cx, p: *mut *mut c_char) -> qboolean {
        let mut token = COM_ParseExt(p, qtrue);

        if *token != b'{' as c_char {
            return qfalse;
        }

        loop {
            token = COM_ParseExt(p, qtrue);

            if Q_stricmp(token, c!("}")) == 0 {
                return qtrue;
            }

            if token.is_null() || *token == 0 {
                return qfalse;
            }

            CG_ParseMenu(cx, token);
        }
    }

    pub unsafe extern "C-unwind" fn CG_LoadMenus(mut cx: Cx, menuFile: *const c_char) {
        let mut f: fileHandle_t = 0;
        let buf = addr_of_mut!(cx.CG_LoadMenus_buf) as *mut c_char;

        let start = trap_Milliseconds();

        let mut len = trap_FS_FOpenFile(cstr(menuFile), Some(&mut f), FS_READ);
        if f == 0 {
            trap_Error(cstr(va!(c!("^3menu file not found: %s, using default\n"), menuFile)));
            len = trap_FS_FOpenFile(c"ui/hud.txt", Some(&mut f), FS_READ);
            if f == 0 {
                trap_Error(cstr(
                    va!(c!("^1default menu file not found: ui/hud.txt, unable to continue!\n"), menuFile,),
                ));
            }
        }

        if len >= MAX_MENUDEFFILE as c_int {
            trap_Error(cstr(va!(
                c!("^1menu file too large: %s is %i, max allowed is %i"),
                menuFile,
                len,
                MAX_MENUDEFFILE as c_int,
            )));
            trap_FS_FCloseFile(f);
            return;
        }

        trap_FS_Read(buf_mut(buf as *mut c_char, len), f);
        *buf.offset(len as isize) = 0;
        trap_FS_FCloseFile(f);

        COM_Compress(buf);

        Menu_Reset();

        let mut p = buf;

        loop {
            let token = COM_ParseExt(&mut p, qtrue);
            if token.is_null() || *token == 0 || *token == b'}' as c_char {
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

            if Q_stricmp(token, c!("}")) == 0 {
                break;
            }

            if Q_stricmp(token, c!("loadmenu")) == 0 {
                if CG_Load_Menu(cx, &mut p) != 0 {
                    continue;
                } else {
                    break;
                }
            }
        }

        com_printf!(c!("UI menu load time = %d milli seconds\n"), trap_Milliseconds().wrapping_sub(start));
    }

    unsafe extern "C-unwind" fn CG_OwnerDrawHandleKey(
        _ownerDraw: c_int,
        _flags: c_int,
        _special: *mut f32,
        _key: c_int,
    ) -> qboolean {
        qfalse
    }

    unsafe extern "C-unwind" fn CG_FeederCount(cx: Cx, feederID: f32) -> c_int {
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

    /// CG_FeederCount as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
    unsafe extern "C-unwind" fn CG_FeederCount_cb(feederID: f32) -> c_int {
        CG_FeederCount(Cx::entry(), feederID)
    }

    pub unsafe extern "C-unwind" fn CG_SetScoreSelection(mut cx: Cx, p: *mut c_void) {
        let menu = p as *mut menuDef_t;
        let ps = addr_of_mut!(cx.cg.snap_mut().ps);
        let mut red = 0;
        let mut blue = 0;
        for i in 0..cx.cg.numScores.max(0) {
            if cx.cg.scores[i as usize].team == TEAM_RED {
                red += 1;
            } else if cx.cg.scores[i as usize].team == TEAM_BLUE {
                blue += 1;
            }
            if (*ps).clientNum == cx.cg.scores[i as usize].client {
                cx.cg.selectedScore = i;
            }
        }

        if menu.is_null() {
            // just interested in setting the selected score
            return;
        }

        if cx.cgs.gametype >= GT_TEAM {
            let mut feeder = FEEDER_REDTEAM_LIST as c_int;
            let mut i = red;
            if cx.cg.scores[cx.cg.selectedScore as usize].team == TEAM_BLUE {
                feeder = FEEDER_BLUETEAM_LIST as c_int;
                i = blue;
            }
            Menu_SetFeederSelection(menu, feeder, i, null_mut());
        } else {
            Menu_SetFeederSelection(menu, FEEDER_SCOREBOARD as c_int, cx.cg.selectedScore, null_mut());
        }
    }

    // FIXME: might need to cache this info
    unsafe fn CG_InfoFromScoreIndex(
        mut cx: Cx,
        index: c_int,
        team: c_int,
        scoreIndex: *mut c_int,
    ) -> *mut clientInfo_t {
        if cx.cgs.gametype >= GT_TEAM {
            let mut count = 0;
            for i in 0..cx.cg.numScores.max(0) {
                if cx.cg.scores[i as usize].team as c_int == team {
                    if count == index {
                        *scoreIndex = i;
                        let slot = cx.cg.scores[i as usize].client as usize;
                        return addr_of_mut!(cx.cgs.clientinfo[slot]);
                    }
                    count += 1;
                }
            }
        }
        *scoreIndex = index;
        let slot = cx.cg.scores[index as usize].client as usize;
        addr_of_mut!(cx.cgs.clientinfo[slot])
    }

    unsafe extern "C-unwind" fn CG_FeederItemText(
        mut cx: Cx,
        feederID: f32,
        index: c_int,
        column: c_int,
        handle: *mut qhandle_t,
    ) -> *const c_char {
        let mut scoreIndex: c_int = 0;
        let mut team: c_int = -1;

        *handle = -1;

        if feederID == FEEDER_REDTEAM_LIST as f32 {
            team = TEAM_RED as c_int;
        } else if feederID == FEEDER_BLUETEAM_LIST as f32 {
            team = TEAM_BLUE as c_int;
        }

        let info = CG_InfoFromScoreIndex(cx, index, team, &mut scoreIndex);
        let sp = addr_of_mut!(cx.cg.scores[scoreIndex as usize]);

        if !info.is_null() && (*info).infoValid != 0 {
            match column {
                0 => {
                    let flag = |pw: powerup_t| (*info).powerups & (1 << pw) != 0;
                    let icon = |pw: powerup_t| {
                        let item = BG_FindItemForPowerup(pw);
                        cx.cg_items[item.offset_from(bg_itemlist.as_ptr()) as usize].icon
                    };
                    if flag(PW_NEUTRALFLAG) {
                        *handle = icon(PW_NEUTRALFLAG);
                    } else if flag(PW_REDFLAG) {
                        *handle = icon(PW_REDFLAG);
                    } else if flag(PW_BLUEFLAG) {
                        *handle = icon(PW_BLUEFLAG);
                    } else {
                        if (*info).botSkill > 0 && (*info).botSkill <= 5 {
                            *handle = cx.cgs.media.botSkillShaders[((*info).botSkill - 1) as usize];
                        } else if (*info).handicap < 100 {
                            return va!(c!("%i"), (*info).handicap);
                        }
                    }
                }
                1 => {
                    if team == -1 {
                        return c!("");
                    } else {
                        *handle = CG_StatusHandle(cx, (*info).teamTask);
                    }
                }
                2 => {
                    // the shift wraps as x86's (see the module comment)
                    if cx.cg.snap().ps.stats[STAT_CLIENTS_READY as usize] & 1i32.wrapping_shl((*sp).client as u32) != 0
                    {
                        return c!("Ready");
                    }
                    if team == -1 {
                        if cx.cgs.gametype == GT_TOURNAMENT {
                            return va!(c!("%i/%i"), (*info).wins, (*info).losses);
                        } else if (*info).infoValid != 0 && (*info).team == TEAM_SPECTATOR {
                            return c!("Spectator");
                        } else {
                            return c!("");
                        }
                    } else {
                        if (*info).teamLeader != 0 {
                            return c!("Leader");
                        }
                    }
                }
                3 => return (*info).name.as_ptr(),
                4 => return va!(c!("%i"), (*info).score),
                5 => return va!(c!("%4i"), (*sp).time),
                6 => {
                    if (*sp).ping == -1 {
                        return c!("connecting");
                    }
                    return va!(c!("%4i"), (*sp).ping);
                }
                _ => {}
            }
        }

        c!("")
    }

    /// CG_FeederItemText as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
    unsafe extern "C-unwind" fn CG_FeederItemText_cb(
        feederID: f32,
        index: c_int,
        column: c_int,
        handle: *mut qhandle_t,
    ) -> *const c_char {
        CG_FeederItemText(Cx::entry(), feederID, index, column, handle)
    }

    unsafe extern "C-unwind" fn CG_FeederItemImage(_feederID: f32, _index: c_int) -> qhandle_t {
        0
    }

    unsafe extern "C-unwind" fn CG_FeederSelection(mut cx: Cx, feederID: f32, index: c_int) {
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

    /// CG_FeederSelection as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
    unsafe extern "C-unwind" fn CG_FeederSelection_cb(feederID: f32, index: c_int) {
        CG_FeederSelection(Cx::entry(), feederID, index)
    }

    unsafe extern "C-unwind" fn CG_Cvar_Get(cvar: *const c_char) -> f32 {
        let mut buff = [0 as c_char; 128];
        trap_Cvar_VariableStringBuffer(cstr(cvar), &mut buff);
        atof(buff.as_ptr()) as f32
    }

    pub unsafe extern "C-unwind" fn CG_Text_PaintWithCursor(
        cx: Cx,
        x: f32,
        y: f32,
        scale: f32,
        color: *mut vec_t,
        text: *const c_char,
        _cursorPos: c_int,
        _cursor: c_char,
        limit: c_int,
        style: c_int,
    ) {
        CG_Text_Paint(cx, x, y, scale, color, text, 0.0, limit, style);
    }

    /// CG_Text_PaintWithCursor as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
    pub unsafe extern "C-unwind" fn CG_Text_PaintWithCursor_cb(
        x: f32,
        y: f32,
        scale: f32,
        color: *mut vec_t,
        text: *const c_char,
        cursorPos: c_int,
        cursor: c_char,
        limit: c_int,
        style: c_int,
    ) {
        CG_Text_PaintWithCursor(Cx::entry(), x, y, scale, color, text, cursorPos, cursor, limit, style)
    }

    unsafe extern "C-unwind" fn CG_OwnerDrawWidth(cx: Cx, ownerDraw: c_int, scale: f32) -> c_int {
        match ownerDraw {
            CG_GAME_TYPE => CG_Text_Width(cx, CG_GameTypeString(cx), scale, 0),
            CG_GAME_STATUS => CG_Text_Width(cx, CG_GetGameStatusText(cx), scale, 0),
            CG_KILLER => CG_Text_Width(cx, CG_GetKillerText(cx), scale, 0),
            CG_RED_NAME => CG_Text_Width(cx, cx.cv.cg_redTeamName.string.as_ptr(), scale, 0),
            CG_BLUE_NAME => CG_Text_Width(cx, cx.cv.cg_blueTeamName.string.as_ptr(), scale, 0),
            _ => 0,
        }
    }

    /// CG_OwnerDrawWidth as ui_shared's display context or pmove calls it: the state from [`Cx::entry`]
    unsafe extern "C-unwind" fn CG_OwnerDrawWidth_cb(ownerDraw: c_int, scale: f32) -> c_int {
        CG_OwnerDrawWidth(Cx::entry(), ownerDraw, scale)
    }

    unsafe extern "C-unwind" fn CG_PlayCinematic(name: *const c_char, x: f32, y: f32, w: f32, h: f32) -> c_int {
        trap_CIN_PlayCinematic(cstr(name), c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h), CIN_loop as c_int)
    }

    unsafe extern "C-unwind" fn CG_StopCinematic(handle: c_int) {
        trap_CIN_StopCinematic(handle);
    }

    unsafe extern "C-unwind" fn CG_DrawCinematic(handle: c_int, x: f32, y: f32, w: f32, h: f32) {
        trap_CIN_SetExtents(handle, c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h));
        trap_CIN_DrawCinematic(handle);
    }

    unsafe extern "C-unwind" fn CG_RunCinematicFrame(handle: c_int) {
        trap_CIN_RunCinematic(handle);
    }

    /// CG_LoadHudMenu
    pub unsafe extern "C-unwind" fn CG_LoadHudMenu(mut cx: Cx) {
        let mut buff = [0 as c_char; 1024];

        cx.cgDC.registerShaderNoMip = Some(dc::trap_R_RegisterShaderNoMip);
        cx.cgDC.setColor = Some(dc::trap_R_SetColor);
        cx.cgDC.drawHandlePic = Some(CG_DrawPic_cb);
        cx.cgDC.drawStretchPic = Some(dc::trap_R_DrawStretchPic);
        cx.cgDC.drawText = Some(CG_Text_Paint_cb);
        cx.cgDC.textWidth = Some(CG_Text_Width_cb);
        cx.cgDC.textHeight = Some(CG_Text_Height_cb);
        cx.cgDC.registerModel = Some(dc::trap_R_RegisterModel);
        cx.cgDC.modelBounds = Some(dc::trap_R_ModelBounds);
        cx.cgDC.fillRect = Some(CG_FillRect_cb);
        cx.cgDC.drawRect = Some(CG_DrawRect_cb);
        cx.cgDC.drawSides = Some(CG_DrawSides_cb);
        cx.cgDC.drawTopBottom = Some(CG_DrawTopBottom_cb);
        cx.cgDC.clearScene = Some(dc::trap_R_ClearScene);
        cx.cgDC.addRefEntityToScene = Some(dc::trap_R_AddRefEntityToScene);
        cx.cgDC.renderScene = Some(dc::trap_R_RenderScene);
        cx.cgDC.registerFont = Some(dc::trap_R_RegisterFont);
        cx.cgDC.ownerDrawItem = Some(CG_OwnerDraw_cb);
        cx.cgDC.getValue = Some(CG_GetValue_cb);
        cx.cgDC.ownerDrawVisible = Some(CG_OwnerDrawVisible_cb);
        cx.cgDC.runScript = Some(CG_RunMenuScript);
        cx.cgDC.getTeamColor = Some(CG_GetTeamColor_cb);
        cx.cgDC.setCVar = Some(dc::trap_Cvar_Set);
        cx.cgDC.getCVarString = Some(dc::trap_Cvar_VariableStringBuffer);
        cx.cgDC.getCVarValue = Some(CG_Cvar_Get);
        cx.cgDC.drawTextWithCursor = Some(CG_Text_PaintWithCursor_cb);
        //cgDC.setOverstrikeMode = &trap_Key_SetOverstrikeMode;
        //cgDC.getOverstrikeMode = &trap_Key_GetOverstrikeMode;
        cx.cgDC.startLocalSound = Some(dc::trap_S_StartLocalSound);
        cx.cgDC.ownerDrawHandleKey = Some(CG_OwnerDrawHandleKey);
        cx.cgDC.feederCount = Some(CG_FeederCount_cb);
        cx.cgDC.feederItemImage = Some(CG_FeederItemImage);
        cx.cgDC.feederItemText = Some(CG_FeederItemText_cb);
        cx.cgDC.feederSelection = Some(CG_FeederSelection_cb);
        //cgDC.setBinding = &trap_Key_SetBinding;
        //cgDC.getBindingBuf = &trap_Key_GetBindingBuf;
        //cgDC.keynumToStringBuf = &trap_Key_KeynumToStringBuf;
        //cgDC.executeText = &trap_Cmd_ExecuteText;
        cx.cgDC.Error = Some(Com_Error);
        cx.cgDC.Print = Some(Com_Printf);
        cx.cgDC.ownerDrawWidth = Some(CG_OwnerDrawWidth_cb);
        //cgDC.Pause = &CG_Pause;
        cx.cgDC.registerSound = Some(dc::trap_S_RegisterSound);
        cx.cgDC.startBackgroundTrack = Some(dc::trap_S_StartBackgroundTrack);
        cx.cgDC.stopBackgroundTrack = Some(dc::trap_S_StopBackgroundTrack);
        cx.cgDC.playCinematic = Some(CG_PlayCinematic);
        cx.cgDC.stopCinematic = Some(CG_StopCinematic);
        cx.cgDC.drawCinematic = Some(CG_DrawCinematic);
        cx.cgDC.runCinematicFrame = Some(CG_RunCinematicFrame);

        Init_Display(addr_of_mut!(cx.cgDC));

        Menu_Reset();

        trap_Cvar_VariableStringBuffer(c"cg_hudFiles", &mut buff);
        let mut hudSet = buff.as_ptr();
        if *hudSet == 0 {
            hudSet = c!("ui/hud.txt");
        }

        CG_LoadMenus(cx, hudSet);
    }

    /// CG_AssetCache
    pub unsafe extern "C-unwind" fn CG_AssetCache(mut cx: Cx) {
        //if (Assets.textFont == NULL) {
        //  trap_R_RegisterFont("fonts/arial.ttf", 72, &Assets.textFont);
        //}
        //Assets.background = trap_R_RegisterShaderNoMip( ASSET_BACKGROUND );
        //Com_Printf("Menu Size: %i bytes\n", sizeof(Menus));
        cx.cgDC.Assets.gradientBar = trap_R_RegisterShaderNoMip(cstr(ASSET_GRADIENTBAR.as_ptr() as *const c_char));
        cx.cgDC.Assets.fxBasePic = trap_R_RegisterShaderNoMip(cstr(ART_FX_BASE.as_ptr() as *const c_char));
        cx.cgDC.Assets.fxPic[0] = trap_R_RegisterShaderNoMip(cstr(ART_FX_RED.as_ptr() as *const c_char));
        cx.cgDC.Assets.fxPic[1] = trap_R_RegisterShaderNoMip(cstr(ART_FX_YELLOW.as_ptr() as *const c_char));
        cx.cgDC.Assets.fxPic[2] = trap_R_RegisterShaderNoMip(cstr(ART_FX_GREEN.as_ptr() as *const c_char));
        cx.cgDC.Assets.fxPic[3] = trap_R_RegisterShaderNoMip(cstr(ART_FX_TEAL.as_ptr() as *const c_char));
        cx.cgDC.Assets.fxPic[4] = trap_R_RegisterShaderNoMip(cstr(ART_FX_BLUE.as_ptr() as *const c_char));
        cx.cgDC.Assets.fxPic[5] = trap_R_RegisterShaderNoMip(cstr(ART_FX_CYAN.as_ptr() as *const c_char));
        cx.cgDC.Assets.fxPic[6] = trap_R_RegisterShaderNoMip(cstr(ART_FX_WHITE.as_ptr() as *const c_char));
        cx.cgDC.Assets.scrollBar = trap_R_RegisterShaderNoMip(cstr(ASSET_SCROLLBAR.as_ptr() as *const c_char));
        cx.cgDC.Assets.scrollBarArrowDown =
            trap_R_RegisterShaderNoMip(cstr(ASSET_SCROLLBAR_ARROWDOWN.as_ptr() as *const c_char));
        cx.cgDC.Assets.scrollBarArrowUp =
            trap_R_RegisterShaderNoMip(cstr(ASSET_SCROLLBAR_ARROWUP.as_ptr() as *const c_char));
        cx.cgDC.Assets.scrollBarArrowLeft =
            trap_R_RegisterShaderNoMip(cstr(ASSET_SCROLLBAR_ARROWLEFT.as_ptr() as *const c_char));
        cx.cgDC.Assets.scrollBarArrowRight =
            trap_R_RegisterShaderNoMip(cstr(ASSET_SCROLLBAR_ARROWRIGHT.as_ptr() as *const c_char));
        cx.cgDC.Assets.scrollBarThumb = trap_R_RegisterShaderNoMip(cstr(ASSET_SCROLL_THUMB.as_ptr() as *const c_char));
        cx.cgDC.Assets.sliderBar = trap_R_RegisterShaderNoMip(cstr(ASSET_SLIDER_BAR.as_ptr() as *const c_char));
        cx.cgDC.Assets.sliderThumb = trap_R_RegisterShaderNoMip(cstr(ASSET_SLIDER_THUMB.as_ptr() as *const c_char));
    }
}

/// CG_Init: called after every level change or subsystem restart. Will
/// perform callbacks to make the loading info screen update.
pub unsafe extern "C-unwind" fn CG_Init(
    mut cx: Cx,
    serverMessageNum: c_int,
    serverCommandSequence: c_int,
    clientNum: c_int,
) {
    // not in id's C: the QVM's rand() seed is 0 whenever the engine loads
    // it; a native module may stay loaded, so start the sequence again
    // (bg_lib.rs)
    srand(0);

    // clear everything
    std::ptr::write_bytes(addr_of_mut!(cx.cgs), 0, 1);
    std::ptr::write_bytes(addr_of_mut!(cx.cg), 0, 1);
    std::ptr::write_bytes(addr_of_mut!(cx.cg_entities), 0, 1);
    std::ptr::write_bytes(addr_of_mut!(cx.cg_weapons), 0, 1);
    std::ptr::write_bytes(addr_of_mut!(cx.cg_items), 0, 1);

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
    if strcmp(s, GAME_VERSION.as_ptr() as *const c_char) != 0 {
        cg_error!(c!("Client/Server game mismatch: %s/%s"), GAME_VERSION.as_ptr() as *const c_char, s);
    }

    let s = CG_ConfigString(cx, CS_LEVEL_START_TIME as c_int);
    cx.cgs.levelStartTime = atoi(s);

    CG_ParseServerinfo(cx);

    // load the new map
    CG_LoadingString(cx, c!("collision map"));

    trap_CM_LoadMap(cstr(cx.cgs.mapname.as_ptr()));

    #[cfg(missionpack)]
    String_Init();

    cx.cg.loading = qtrue; // force players to load instead of defer

    CG_LoadingString(cx, c!("sounds"));

    CG_RegisterSounds(cx);

    CG_LoadingString(cx, c!("graphics"));

    CG_RegisterGraphics(cx);

    CG_LoadingString(cx, c!("clients"));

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

    CG_LoadingString(cx, c!(""));

    #[cfg(missionpack)]
    CG_InitTeamChat(cx);

    CG_ShaderStateChanged(cx);

    trap_S_ClearLoopingSounds(true);
}

/// CG_Shutdown: called before every level change or subsystem restart
pub unsafe extern "C-unwind" fn CG_Shutdown() {
    // some mods may need to do cleanup work here,
    // like closing files or archiving session data
}

// CG_EventHandling
//  type 0 - no event handling
//       1 - team menu
//       2 - hud editor
#[cfg(not(missionpack))]
pub unsafe extern "C-unwind" fn CG_EventHandling(_cx: Cx, _type_: c_int) {}

#[cfg(not(missionpack))]
pub unsafe extern "C-unwind" fn CG_KeyEvent(_cx: Cx, _key: c_int, _down: qboolean) {}

#[cfg(not(missionpack))]
pub unsafe extern "C-unwind" fn CG_MouseEvent(_cx: Cx, _x: c_int, _y: c_int) {}
