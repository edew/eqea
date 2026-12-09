//! cg_main.c: initialization and primary entry point for cgame: vmMain,
//! the globals and cvars, media registration, and (missionpack) the HUD
//! menus' display context.
//!
//! The variadic functions are defined with `q3shared::variadic!` in the
//! private module `def`; Rust code calls them through the `extern "C"`
//! declarations below.
//!
//! Found in the C (ub-patches/03 for the oracle, so it does the same):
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

unsafe extern "C" {
    pub fn CG_Printf(msg: *const c_char, ...);
    pub fn CG_Error(msg: *const c_char, ...);
}

#[cfg(missionpack)]
unsafe extern "C" {
    // cg_newdraw.c in the missionpack (private: they shadow, and never
    // clash with, the declarations or definitions cg_newdraw.rs exports)
    fn CG_KeyEvent(key: c_int, down: qboolean);
    fn CG_MouseEvent(x: c_int, y: c_int);
    fn CG_EventHandling(type_: c_int);
    static mut drawTeamOverlayModificationCount: c_int;
}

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

#[cfg(missionpack)]
#[no_mangle]
pub static mut cgDC: displayContextDef_t = unsafe { std::mem::zeroed() };

#[no_mangle]
pub static mut forceModelModificationCount: c_int = -1;

/// vmMain: this is the only way control passes into the module.
#[no_mangle]
pub unsafe extern "C" fn vmMain(
    command: c_int, arg0: c_int, arg1: c_int, arg2: c_int, _arg3: c_int, _arg4: c_int, _arg5: c_int,
    _arg6: c_int, _arg7: c_int, _arg8: c_int, _arg9: c_int, _arg10: c_int, _arg11: c_int,
) -> isize {
    match command {
        CG_INIT => {
            CG_Init(arg0, arg1, arg2);
            return 0;
        }
        CG_SHUTDOWN => {
            CG_Shutdown();
            return 0;
        }
        CG_CONSOLE_COMMAND => return CG_ConsoleCommand() as isize,
        CG_DRAW_ACTIVE_FRAME => {
            CG_DrawActiveFrame(arg0, arg1 as stereoFrame_t, arg2 as qboolean);
            return 0;
        }
        CG_CROSSHAIR_PLAYER => return CG_CrosshairPlayer() as isize,
        CG_LAST_ATTACKER => return CG_LastAttacker() as isize,
        CG_KEY_EVENT => {
            CG_KeyEvent(arg0, arg1 as qboolean);
            return 0;
        }
        CG_MOUSE_EVENT => {
            #[cfg(missionpack)]
            {
                cgDC.cursorx = cgs.cursorX;
                cgDC.cursory = cgs.cursorY;
            }
            CG_MouseEvent(arg0, arg1);
            return 0;
        }
        CG_EVENT_HANDLING => {
            CG_EventHandling(arg0);
            return 0;
        }
        _ => {
            CG_Error(c!("vmMain: unknown command %i"), command);
        }
    }
    -1
}

#[no_mangle]
pub static mut cg: cg_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut cgs: cgs_t = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut cg_entities: [centity_t; MAX_GENTITIES as usize] = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut cg_weapons: [weaponInfo_t; MAX_WEAPONS as usize] = unsafe { std::mem::zeroed() };
#[no_mangle]
pub static mut cg_items: [itemInfo_t; MAX_ITEMS as usize] = unsafe { std::mem::zeroed() };

macro_rules! vm_cvars {
    ($($(#[$m:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$m])*
            #[no_mangle]
            pub static mut $name: vmCvar_t = unsafe { std::mem::zeroed() };
        )*
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct cvarTable_t {
    vmCvar: *mut vmCvar_t,
    cvarName: *const c_char,
    defaultString: *const c_char,
    cvarFlags: c_int,
}

macro_rules! cv {
    ($v:ident, $name:literal, $def:expr, $flags:expr) => {
        cvarTable_t { vmCvar: unsafe { addr_of_mut!($v) }, cvarName: c!($name), defaultString: $def, cvarFlags: $flags }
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
    cg_hudFiles,
    cg_scorePlum,
    cg_smoothClients,
    pmove_fixed,
    //vmCvar_t	cg_pmove_fixed;
    pmove_msec,
    cg_pmove_msec,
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

static mut cvarTable: [cvarTable_t; CVAR_TABLE_SIZE] = [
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
    #[cfg(missionpack)] cv!(cg_deferPlayers, "cg_deferPlayers", c!("0"), CVAR_ARCHIVE as c_int),
    #[cfg(not(missionpack))] cv!(cg_deferPlayers, "cg_deferPlayers", c!("1"), CVAR_ARCHIVE as c_int),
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
    #[cfg(missionpack)] cv!(cg_redTeamName, "g_redteam", DEFAULT_REDTEAM_NAME.as_ptr() as *const c_char, CVAR_ARCHIVE as c_int | CVAR_SERVERINFO as c_int | CVAR_USERINFO as c_int),
    #[cfg(missionpack)] cv!(cg_blueTeamName, "g_blueteam", DEFAULT_BLUETEAM_NAME.as_ptr() as *const c_char, CVAR_ARCHIVE as c_int | CVAR_SERVERINFO as c_int | CVAR_USERINFO as c_int),
    #[cfg(missionpack)] cv!(cg_currentSelectedPlayer, "cg_currentSelectedPlayer", c!("0"), CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)] cv!(cg_currentSelectedPlayerName, "cg_currentSelectedPlayerName", c!(""), CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)] cv!(cg_singlePlayer, "ui_singlePlayerActive", c!("0"), CVAR_USERINFO as c_int),
    #[cfg(missionpack)] cv!(cg_enableDust, "g_enableDust", c!("0"), CVAR_SERVERINFO as c_int),
    #[cfg(missionpack)] cv!(cg_enableBreath, "g_enableBreath", c!("0"), CVAR_SERVERINFO as c_int),
    #[cfg(missionpack)] cv!(cg_singlePlayerActive, "ui_singlePlayerActive", c!("0"), CVAR_USERINFO as c_int),
    #[cfg(missionpack)] cv!(cg_recordSPDemo, "ui_recordSPDemo", c!("0"), CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)] cv!(cg_recordSPDemoName, "ui_recordSPDemoName", c!(""), CVAR_ARCHIVE as c_int),
    #[cfg(missionpack)] cv!(cg_obeliskRespawnDelay, "g_obeliskRespawnDelay", c!("10"), CVAR_SERVERINFO as c_int),
    #[cfg(missionpack)] cv!(cg_hudFiles, "cg_hudFiles", c!("ui/hud.txt"), CVAR_ARCHIVE as c_int),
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

/// CG_RegisterCvars
#[no_mangle]
pub unsafe extern "C" fn CG_RegisterCvars() {
    let mut var = [0 as c_char; MAX_TOKEN_CHARS as usize];

    for cv in cvarTable.iter() {
        trap_Cvar_Register(cv.vmCvar, cv.cvarName, cv.defaultString, cv.cvarFlags);
    }

    // see if we are also running the server on this machine
    trap_Cvar_VariableStringBuffer(c!("sv_running"), var.as_mut_ptr(), var.len() as c_int);
    cgs.localServer = atoi(var.as_ptr());

    forceModelModificationCount = cg_forceModel.modificationCount;

    let flags = CVAR_USERINFO as c_int | CVAR_ARCHIVE as c_int;
    trap_Cvar_Register(null_mut(), c!("model"), DEFAULT_MODEL.as_ptr() as *const c_char, flags);
    trap_Cvar_Register(null_mut(), c!("headmodel"), DEFAULT_MODEL.as_ptr() as *const c_char, flags);
    trap_Cvar_Register(null_mut(), c!("team_model"), DEFAULT_TEAM_MODEL.as_ptr() as *const c_char, flags);
    trap_Cvar_Register(null_mut(), c!("team_headmodel"), DEFAULT_TEAM_HEAD.as_ptr() as *const c_char, flags);
}

/// CG_ForceModelChange
unsafe fn CG_ForceModelChange() {
    for i in 0..MAX_CLIENTS as c_int {
        let clientInfo = CG_ConfigString(CS_PLAYERS as c_int + i);
        if *clientInfo == 0 {
            continue;
        }
        CG_NewClientInfo(i);
    }
}

/// CG_UpdateCvars
#[no_mangle]
pub unsafe extern "C" fn CG_UpdateCvars() {
    for cv in cvarTable.iter() {
        trap_Cvar_Update(cv.vmCvar);
    }

    // check for modications here

    // If team overlay is on, ask for updates from the server.  If its off,
    // let the server know so we don't receive it
    if drawTeamOverlayModificationCount != cg_drawTeamOverlay.modificationCount {
        drawTeamOverlayModificationCount = cg_drawTeamOverlay.modificationCount;

        if cg_drawTeamOverlay.integer > 0 {
            trap_Cvar_Set(c!("teamoverlay"), c!("1"));
        } else {
            trap_Cvar_Set(c!("teamoverlay"), c!("0"));
        }
        // FIXME E3 HACK
        trap_Cvar_Set(c!("teamoverlay"), c!("1"));
    }

    // if force model changed
    if forceModelModificationCount != cg_forceModel.modificationCount {
        forceModelModificationCount = cg_forceModel.modificationCount;
        CG_ForceModelChange();
    }
}

#[no_mangle]
pub unsafe extern "C" fn CG_CrosshairPlayer() -> c_int {
    if cg.time > cg.crosshairClientTime.wrapping_add(1000) {
        return -1;
    }
    cg.crosshairClientNum
}

#[no_mangle]
pub unsafe extern "C" fn CG_LastAttacker() -> c_int {
    if cg.attackerTime == 0 {
        return -1;
    }
    (*cg.snap).ps.persistant[PERS_ATTACKER as usize]
}

mod def {
    use super::*;

    unsafe extern "C" fn cg_printf(msg: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), msg, argptr);

        trap_Print(text.as_ptr());
    }
    q3shared::variadic!(CG_Printf / 1 => cg_printf);

    unsafe extern "C" fn cg_error(msg: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), msg, argptr);

        trap_Error(text.as_ptr());
    }
    q3shared::variadic!(CG_Error / 1 => cg_error);

    // #ifndef CGAME_HARD_LINKED
    // this is only here so the functions in q_shared.c and bg_*.c can link (FIXME)

    unsafe extern "C" fn com_error(_level: c_int, error: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), error, argptr);

        super::CG_Error(c!("%s"), text.as_ptr());
    }
    q3shared::variadic!(Com_Error / 2 => com_error);

    unsafe extern "C" fn com_printf(msg: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), msg, argptr);

        super::CG_Printf(c!("%s"), text.as_ptr());
    }
    q3shared::variadic!(Com_Printf / 1 => com_printf);
}

/// CG_Argv
#[no_mangle]
pub unsafe extern "C" fn CG_Argv(arg: c_int) -> *const c_char {
    // named as the C's static, which the lockstep sees passed to trap_Argv
    static mut buffer: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];
    let b = addr_of_mut!(buffer) as *mut c_char;

    trap_Argv(arg, b, MAX_STRING_CHARS as c_int);

    b
}

//========================================================================

/// CG_RegisterItemSounds: the server says this item is used on this level
unsafe fn CG_RegisterItemSounds(itemNum: c_int) {
    let mut data = [0 as c_char; MAX_QPATH as usize];

    let item = (addr_of_mut!(bg_itemlist) as *mut gitem_t).offset(itemNum as isize);

    if !(*item).pickup_sound.is_null() {
        trap_S_RegisterSound((*item).pickup_sound, qfalse);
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
            CG_Error(c!("PrecacheItem: %s has bad precache string"), (*item).classname);
            return;
        }
        std::ptr::copy_nonoverlapping(start, data.as_mut_ptr(), len as usize);
        data[len as usize] = 0;
        if *s != 0 {
            s = s.add(1);
        }

        if strcmp(data.as_ptr().offset(len as isize - 3), c!("wav")) == 0 {
            trap_S_RegisterSound(data.as_ptr(), qfalse);
        }
    }
}

/// CG_RegisterSounds: called during a precache command
unsafe fn CG_RegisterSounds() {
    let mut items = [0 as c_char; MAX_ITEMS as usize + 1];
    let mut name = [0 as c_char; MAX_QPATH as usize];

    // voice commands
    #[cfg(missionpack)]
    CG_LoadVoiceChats();

    cgs.media.oneMinuteSound = trap_S_RegisterSound(c!("sound/feedback/1_minute.wav"), qtrue);
    cgs.media.fiveMinuteSound = trap_S_RegisterSound(c!("sound/feedback/5_minute.wav"), qtrue);
    cgs.media.suddenDeathSound = trap_S_RegisterSound(c!("sound/feedback/sudden_death.wav"), qtrue);
    cgs.media.oneFragSound = trap_S_RegisterSound(c!("sound/feedback/1_frag.wav"), qtrue);
    cgs.media.twoFragSound = trap_S_RegisterSound(c!("sound/feedback/2_frags.wav"), qtrue);
    cgs.media.threeFragSound = trap_S_RegisterSound(c!("sound/feedback/3_frags.wav"), qtrue);
    cgs.media.count3Sound = trap_S_RegisterSound(c!("sound/feedback/three.wav"), qtrue);
    cgs.media.count2Sound = trap_S_RegisterSound(c!("sound/feedback/two.wav"), qtrue);
    cgs.media.count1Sound = trap_S_RegisterSound(c!("sound/feedback/one.wav"), qtrue);
    cgs.media.countFightSound = trap_S_RegisterSound(c!("sound/feedback/fight.wav"), qtrue);
    cgs.media.countPrepareSound = trap_S_RegisterSound(c!("sound/feedback/prepare.wav"), qtrue);
    #[cfg(missionpack)]
    {
        cgs.media.countPrepareTeamSound = trap_S_RegisterSound(c!("sound/feedback/prepare_team.wav"), qtrue);
    }

    if cgs.gametype >= GT_TEAM || cg_buildScript.integer != 0 {

        cgs.media.captureAwardSound = trap_S_RegisterSound(c!("sound/teamplay/flagcapture_yourteam.wav"), qtrue);
        cgs.media.redLeadsSound = trap_S_RegisterSound(c!("sound/feedback/redleads.wav"), qtrue);
        cgs.media.blueLeadsSound = trap_S_RegisterSound(c!("sound/feedback/blueleads.wav"), qtrue);
        cgs.media.teamsTiedSound = trap_S_RegisterSound(c!("sound/feedback/teamstied.wav"), qtrue);
        cgs.media.hitTeamSound = trap_S_RegisterSound(c!("sound/feedback/hit_teammate.wav"), qtrue);

        cgs.media.redScoredSound = trap_S_RegisterSound(c!("sound/teamplay/voc_red_scores.wav"), qtrue);
        cgs.media.blueScoredSound = trap_S_RegisterSound(c!("sound/teamplay/voc_blue_scores.wav"), qtrue);

        cgs.media.captureYourTeamSound = trap_S_RegisterSound(c!("sound/teamplay/flagcapture_yourteam.wav"), qtrue);
        cgs.media.captureOpponentSound = trap_S_RegisterSound(c!("sound/teamplay/flagcapture_opponent.wav"), qtrue);

        cgs.media.returnYourTeamSound = trap_S_RegisterSound(c!("sound/teamplay/flagreturn_yourteam.wav"), qtrue);
        cgs.media.returnOpponentSound = trap_S_RegisterSound(c!("sound/teamplay/flagreturn_opponent.wav"), qtrue);

        cgs.media.takenYourTeamSound = trap_S_RegisterSound(c!("sound/teamplay/flagtaken_yourteam.wav"), qtrue);
        cgs.media.takenOpponentSound = trap_S_RegisterSound(c!("sound/teamplay/flagtaken_opponent.wav"), qtrue);

        if cgs.gametype == GT_CTF || cg_buildScript.integer != 0 {
            cgs.media.redFlagReturnedSound = trap_S_RegisterSound(c!("sound/teamplay/voc_red_returned.wav"), qtrue);
            cgs.media.blueFlagReturnedSound = trap_S_RegisterSound(c!("sound/teamplay/voc_blue_returned.wav"), qtrue);
            cgs.media.enemyTookYourFlagSound = trap_S_RegisterSound(c!("sound/teamplay/voc_enemy_flag.wav"), qtrue);
            cgs.media.yourTeamTookEnemyFlagSound = trap_S_RegisterSound(c!("sound/teamplay/voc_team_flag.wav"), qtrue);
        }

        #[cfg(missionpack)]
        {
            if cgs.gametype == GT_1FCTF || cg_buildScript.integer != 0 {
                // FIXME: get a replacement for this sound ?
                cgs.media.neutralFlagReturnedSound = trap_S_RegisterSound(c!("sound/teamplay/flagreturn_opponent.wav"), qtrue);
                cgs.media.yourTeamTookTheFlagSound = trap_S_RegisterSound(c!("sound/teamplay/voc_team_1flag.wav"), qtrue);
                cgs.media.enemyTookTheFlagSound = trap_S_RegisterSound(c!("sound/teamplay/voc_enemy_1flag.wav"), qtrue);
            }

            if cgs.gametype == GT_1FCTF || cgs.gametype == GT_CTF || cg_buildScript.integer != 0 {
                cgs.media.youHaveFlagSound = trap_S_RegisterSound(c!("sound/teamplay/voc_you_flag.wav"), qtrue);
                cgs.media.holyShitSound = trap_S_RegisterSound(c!("sound/feedback/voc_holyshit.wav"), qtrue);
            }

            if cgs.gametype == GT_OBELISK || cg_buildScript.integer != 0 {
                cgs.media.yourBaseIsUnderAttackSound = trap_S_RegisterSound(c!("sound/teamplay/voc_base_attack.wav"), qtrue);
            }
        }
        #[cfg(not(missionpack))]
        {
            cgs.media.youHaveFlagSound = trap_S_RegisterSound(c!("sound/teamplay/voc_you_flag.wav"), qtrue);
            cgs.media.holyShitSound = trap_S_RegisterSound(c!("sound/feedback/voc_holyshit.wav"), qtrue);
            cgs.media.neutralFlagReturnedSound = trap_S_RegisterSound(c!("sound/teamplay/flagreturn_opponent.wav"), qtrue);
            cgs.media.yourTeamTookTheFlagSound = trap_S_RegisterSound(c!("sound/teamplay/voc_team_1flag.wav"), qtrue);
            cgs.media.enemyTookTheFlagSound = trap_S_RegisterSound(c!("sound/teamplay/voc_enemy_1flag.wav"), qtrue);
        }
    }

    cgs.media.tracerSound = trap_S_RegisterSound(c!("sound/weapons/machinegun/buletby1.wav"), qfalse);
    cgs.media.selectSound = trap_S_RegisterSound(c!("sound/weapons/change.wav"), qfalse);
    cgs.media.wearOffSound = trap_S_RegisterSound(c!("sound/items/wearoff.wav"), qfalse);
    cgs.media.useNothingSound = trap_S_RegisterSound(c!("sound/items/use_nothing.wav"), qfalse);
    cgs.media.gibSound = trap_S_RegisterSound(c!("sound/player/gibsplt1.wav"), qfalse);
    cgs.media.gibBounce1Sound = trap_S_RegisterSound(c!("sound/player/gibimp1.wav"), qfalse);
    cgs.media.gibBounce2Sound = trap_S_RegisterSound(c!("sound/player/gibimp2.wav"), qfalse);
    cgs.media.gibBounce3Sound = trap_S_RegisterSound(c!("sound/player/gibimp3.wav"), qfalse);

    #[cfg(missionpack)]
    {
        cgs.media.useInvulnerabilitySound = trap_S_RegisterSound(c!("sound/items/invul_activate.wav"), qfalse);
        cgs.media.invulnerabilityImpactSound1 = trap_S_RegisterSound(c!("sound/items/invul_impact_01.wav"), qfalse);
        cgs.media.invulnerabilityImpactSound2 = trap_S_RegisterSound(c!("sound/items/invul_impact_02.wav"), qfalse);
        cgs.media.invulnerabilityImpactSound3 = trap_S_RegisterSound(c!("sound/items/invul_impact_03.wav"), qfalse);
        cgs.media.invulnerabilityJuicedSound = trap_S_RegisterSound(c!("sound/items/invul_juiced.wav"), qfalse);
        cgs.media.obeliskHitSound1 = trap_S_RegisterSound(c!("sound/items/obelisk_hit_01.wav"), qfalse);
        cgs.media.obeliskHitSound2 = trap_S_RegisterSound(c!("sound/items/obelisk_hit_02.wav"), qfalse);
        cgs.media.obeliskHitSound3 = trap_S_RegisterSound(c!("sound/items/obelisk_hit_03.wav"), qfalse);
        cgs.media.obeliskRespawnSound = trap_S_RegisterSound(c!("sound/items/obelisk_respawn.wav"), qfalse);

        cgs.media.ammoregenSound = trap_S_RegisterSound(c!("sound/items/cl_ammoregen.wav"), qfalse);
        cgs.media.doublerSound = trap_S_RegisterSound(c!("sound/items/cl_doubler.wav"), qfalse);
        cgs.media.guardSound = trap_S_RegisterSound(c!("sound/items/cl_guard.wav"), qfalse);
        cgs.media.scoutSound = trap_S_RegisterSound(c!("sound/items/cl_scout.wav"), qfalse);
    }

    cgs.media.teleInSound = trap_S_RegisterSound(c!("sound/world/telein.wav"), qfalse);
    cgs.media.teleOutSound = trap_S_RegisterSound(c!("sound/world/teleout.wav"), qfalse);
    cgs.media.respawnSound = trap_S_RegisterSound(c!("sound/items/respawn1.wav"), qfalse);

    cgs.media.noAmmoSound = trap_S_RegisterSound(c!("sound/weapons/noammo.wav"), qfalse);

    cgs.media.talkSound = trap_S_RegisterSound(c!("sound/player/talk.wav"), qfalse);
    cgs.media.landSound = trap_S_RegisterSound(c!("sound/player/land1.wav"), qfalse);

    cgs.media.hitSound = trap_S_RegisterSound(c!("sound/feedback/hit.wav"), qfalse);
    #[cfg(missionpack)]
    {
        cgs.media.hitSoundHighArmor = trap_S_RegisterSound(c!("sound/feedback/hithi.wav"), qfalse);
        cgs.media.hitSoundLowArmor = trap_S_RegisterSound(c!("sound/feedback/hitlo.wav"), qfalse);
    }

    cgs.media.impressiveSound = trap_S_RegisterSound(c!("sound/feedback/impressive.wav"), qtrue);
    cgs.media.excellentSound = trap_S_RegisterSound(c!("sound/feedback/excellent.wav"), qtrue);
    cgs.media.deniedSound = trap_S_RegisterSound(c!("sound/feedback/denied.wav"), qtrue);
    cgs.media.humiliationSound = trap_S_RegisterSound(c!("sound/feedback/humiliation.wav"), qtrue);
    cgs.media.assistSound = trap_S_RegisterSound(c!("sound/feedback/assist.wav"), qtrue);
    cgs.media.defendSound = trap_S_RegisterSound(c!("sound/feedback/defense.wav"), qtrue);
    #[cfg(missionpack)]
    {
        cgs.media.firstImpressiveSound = trap_S_RegisterSound(c!("sound/feedback/first_impressive.wav"), qtrue);
        cgs.media.firstExcellentSound = trap_S_RegisterSound(c!("sound/feedback/first_excellent.wav"), qtrue);
        cgs.media.firstHumiliationSound = trap_S_RegisterSound(c!("sound/feedback/first_gauntlet.wav"), qtrue);
    }

    cgs.media.takenLeadSound = trap_S_RegisterSound(c!("sound/feedback/takenlead.wav"), qtrue);
    cgs.media.tiedLeadSound = trap_S_RegisterSound(c!("sound/feedback/tiedlead.wav"), qtrue);
    cgs.media.lostLeadSound = trap_S_RegisterSound(c!("sound/feedback/lostlead.wav"), qtrue);

    #[cfg(missionpack)]
    {
        cgs.media.voteNow = trap_S_RegisterSound(c!("sound/feedback/vote_now.wav"), qtrue);
        cgs.media.votePassed = trap_S_RegisterSound(c!("sound/feedback/vote_passed.wav"), qtrue);
        cgs.media.voteFailed = trap_S_RegisterSound(c!("sound/feedback/vote_failed.wav"), qtrue);
    }

    cgs.media.watrInSound = trap_S_RegisterSound(c!("sound/player/watr_in.wav"), qfalse);
    cgs.media.watrOutSound = trap_S_RegisterSound(c!("sound/player/watr_out.wav"), qfalse);
    cgs.media.watrUnSound = trap_S_RegisterSound(c!("sound/player/watr_un.wav"), qfalse);

    cgs.media.jumpPadSound = trap_S_RegisterSound(c!("sound/world/jumppad.wav"), qfalse);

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
            Com_sprintf(name.as_mut_ptr(), name.len() as c_int, fmt, i + 1);
            cgs.media.footsteps[kind as usize][i as usize] = trap_S_RegisterSound(name.as_ptr(), qfalse);
        }
    }

    // only register the items that the server says we need
    // (a strcpy in the C: see the module comment)
    Q_strncpyz(items.as_mut_ptr(), CG_ConfigString(CS_ITEMS as c_int), items.len() as c_int);

    let mut i: c_int = 1;
    while i < bg_numItems {
        //		if ( items[ i ] == '1' || cg_buildScript.integer ) {
        CG_RegisterItemSounds(i);
        //		}
        i += 1;
    }

    for i in 1..MAX_SOUNDS as c_int {
        let soundName = CG_ConfigString(CS_SOUNDS as c_int + i);
        if *soundName == 0 {
            break;
        }
        if *soundName == b'*' as c_char {
            continue; // custom sound
        }
        cgs.gameSounds[i as usize] = trap_S_RegisterSound(soundName, qfalse);
    }

    // FIXME: only needed with item
    cgs.media.flightSound = trap_S_RegisterSound(c!("sound/items/flight.wav"), qfalse);
    cgs.media.medkitSound = trap_S_RegisterSound(c!("sound/items/use_medkit.wav"), qfalse);
    cgs.media.quadSound = trap_S_RegisterSound(c!("sound/items/damage3.wav"), qfalse);
    cgs.media.sfx_ric1 = trap_S_RegisterSound(c!("sound/weapons/machinegun/ric1.wav"), qfalse);
    cgs.media.sfx_ric2 = trap_S_RegisterSound(c!("sound/weapons/machinegun/ric2.wav"), qfalse);
    cgs.media.sfx_ric3 = trap_S_RegisterSound(c!("sound/weapons/machinegun/ric3.wav"), qfalse);
    cgs.media.sfx_railg = trap_S_RegisterSound(c!("sound/weapons/railgun/railgf1a.wav"), qfalse);
    cgs.media.sfx_rockexp = trap_S_RegisterSound(c!("sound/weapons/rocket/rocklx1a.wav"), qfalse);
    cgs.media.sfx_plasmaexp = trap_S_RegisterSound(c!("sound/weapons/plasma/plasmx1a.wav"), qfalse);
    #[cfg(missionpack)]
    {
        cgs.media.sfx_proxexp = trap_S_RegisterSound(c!("sound/weapons/proxmine/wstbexpl.wav"), qfalse);
        cgs.media.sfx_nghit = trap_S_RegisterSound(c!("sound/weapons/nailgun/wnalimpd.wav"), qfalse);
        cgs.media.sfx_nghitflesh = trap_S_RegisterSound(c!("sound/weapons/nailgun/wnalimpl.wav"), qfalse);
        cgs.media.sfx_nghitmetal = trap_S_RegisterSound(c!("sound/weapons/nailgun/wnalimpm.wav"), qfalse);
        cgs.media.sfx_chghit = trap_S_RegisterSound(c!("sound/weapons/vulcan/wvulimpd.wav"), qfalse);
        cgs.media.sfx_chghitflesh = trap_S_RegisterSound(c!("sound/weapons/vulcan/wvulimpl.wav"), qfalse);
        cgs.media.sfx_chghitmetal = trap_S_RegisterSound(c!("sound/weapons/vulcan/wvulimpm.wav"), qfalse);
        cgs.media.weaponHoverSound = trap_S_RegisterSound(c!("sound/weapons/weapon_hover.wav"), qfalse);
        cgs.media.kamikazeExplodeSound = trap_S_RegisterSound(c!("sound/items/kam_explode.wav"), qfalse);
        cgs.media.kamikazeImplodeSound = trap_S_RegisterSound(c!("sound/items/kam_implode.wav"), qfalse);
        cgs.media.kamikazeFarSound = trap_S_RegisterSound(c!("sound/items/kam_explode_far.wav"), qfalse);
        cgs.media.winnerSound = trap_S_RegisterSound(c!("sound/feedback/voc_youwin.wav"), qfalse);
        cgs.media.loserSound = trap_S_RegisterSound(c!("sound/feedback/voc_youlose.wav"), qfalse);
        cgs.media.youSuckSound = trap_S_RegisterSound(c!("sound/misc/yousuck.wav"), qfalse);

        cgs.media.wstbimplSound = trap_S_RegisterSound(c!("sound/weapons/proxmine/wstbimpl.wav"), qfalse);
        cgs.media.wstbimpmSound = trap_S_RegisterSound(c!("sound/weapons/proxmine/wstbimpm.wav"), qfalse);
        cgs.media.wstbimpdSound = trap_S_RegisterSound(c!("sound/weapons/proxmine/wstbimpd.wav"), qfalse);
        cgs.media.wstbactvSound = trap_S_RegisterSound(c!("sound/weapons/proxmine/wstbactv.wav"), qfalse);
    }

    cgs.media.regenSound = trap_S_RegisterSound(c!("sound/items/regen.wav"), qfalse);
    cgs.media.protectSound = trap_S_RegisterSound(c!("sound/items/protect3.wav"), qfalse);
    cgs.media.n_healthSound = trap_S_RegisterSound(c!("sound/items/n_health.wav"), qfalse);
    cgs.media.hgrenb1aSound = trap_S_RegisterSound(c!("sound/weapons/grenade/hgrenb1a.wav"), qfalse);
    cgs.media.hgrenb2aSound = trap_S_RegisterSound(c!("sound/weapons/grenade/hgrenb2a.wav"), qfalse);

    #[cfg(missionpack)]
    {
        trap_S_RegisterSound(c!("sound/player/james/death1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/james/death2.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/james/death3.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/james/jump1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/james/pain25_1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/james/pain75_1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/james/pain100_1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/james/falling1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/james/gasp.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/james/drown.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/james/fall1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/james/taunt.wav"), qfalse);

        trap_S_RegisterSound(c!("sound/player/janet/death1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/janet/death2.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/janet/death3.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/janet/jump1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/janet/pain25_1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/janet/pain75_1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/janet/pain100_1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/janet/falling1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/janet/gasp.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/janet/drown.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/janet/fall1.wav"), qfalse);
        trap_S_RegisterSound(c!("sound/player/janet/taunt.wav"), qfalse);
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
unsafe fn CG_RegisterGraphics() {
    let mut items = [0 as c_char; MAX_ITEMS as usize + 1];

    // clear any references to old media
    std::ptr::write_bytes(addr_of_mut!(cg.refdef), 0, 1);
    trap_R_ClearScene();

    CG_LoadingString(cgs.mapname.as_ptr());

    trap_R_LoadWorldMap(cgs.mapname.as_ptr());

    // precache status bar pics
    CG_LoadingString(c!("game media"));

    for i in 0..11 {
        cgs.media.numberShaders[i] = trap_R_RegisterShader(sb_nums[i].as_ptr() as *const c_char);
    }

    cgs.media.botSkillShaders[0] = trap_R_RegisterShader(c!("menu/art/skill1.tga"));
    cgs.media.botSkillShaders[1] = trap_R_RegisterShader(c!("menu/art/skill2.tga"));
    cgs.media.botSkillShaders[2] = trap_R_RegisterShader(c!("menu/art/skill3.tga"));
    cgs.media.botSkillShaders[3] = trap_R_RegisterShader(c!("menu/art/skill4.tga"));
    cgs.media.botSkillShaders[4] = trap_R_RegisterShader(c!("menu/art/skill5.tga"));

    cgs.media.viewBloodShader = trap_R_RegisterShader(c!("viewBloodBlend"));

    cgs.media.deferShader = trap_R_RegisterShaderNoMip(c!("gfx/2d/defer.tga"));

    cgs.media.scoreboardName = trap_R_RegisterShaderNoMip(c!("menu/tab/name.tga"));
    cgs.media.scoreboardPing = trap_R_RegisterShaderNoMip(c!("menu/tab/ping.tga"));
    cgs.media.scoreboardScore = trap_R_RegisterShaderNoMip(c!("menu/tab/score.tga"));
    cgs.media.scoreboardTime = trap_R_RegisterShaderNoMip(c!("menu/tab/time.tga"));

    cgs.media.smokePuffShader = trap_R_RegisterShader(c!("smokePuff"));
    cgs.media.smokePuffRageProShader = trap_R_RegisterShader(c!("smokePuffRagePro"));
    cgs.media.shotgunSmokePuffShader = trap_R_RegisterShader(c!("shotgunSmokePuff"));
    #[cfg(missionpack)]
    {
        cgs.media.nailPuffShader = trap_R_RegisterShader(c!("nailtrail"));
        cgs.media.blueProxMine = trap_R_RegisterModel(c!("models/weaphits/proxmineb.md3"));
    }
    cgs.media.plasmaBallShader = trap_R_RegisterShader(c!("sprites/plasma1"));
    cgs.media.bloodTrailShader = trap_R_RegisterShader(c!("bloodTrail"));
    cgs.media.lagometerShader = trap_R_RegisterShader(c!("lagometer"));
    cgs.media.connectionShader = trap_R_RegisterShader(c!("disconnected"));

    cgs.media.waterBubbleShader = trap_R_RegisterShader(c!("waterBubble"));

    cgs.media.tracerShader = trap_R_RegisterShader(c!("gfx/misc/tracer"));
    cgs.media.selectShader = trap_R_RegisterShader(c!("gfx/2d/select"));

    for i in 0..NUM_CROSSHAIRS as c_int {
        cgs.media.crosshairShader[i as usize] = trap_R_RegisterShader(va(c!("gfx/2d/crosshair%c"), b'a' as c_int + i));
    }

    cgs.media.backTileShader = trap_R_RegisterShader(c!("gfx/2d/backtile"));
    cgs.media.noammoShader = trap_R_RegisterShader(c!("icons/noammo"));

    // powerup shaders
    cgs.media.quadShader = trap_R_RegisterShader(c!("powerups/quad"));
    cgs.media.quadWeaponShader = trap_R_RegisterShader(c!("powerups/quadWeapon"));
    cgs.media.battleSuitShader = trap_R_RegisterShader(c!("powerups/battleSuit"));
    cgs.media.battleWeaponShader = trap_R_RegisterShader(c!("powerups/battleWeapon"));
    cgs.media.invisShader = trap_R_RegisterShader(c!("powerups/invisibility"));
    cgs.media.regenShader = trap_R_RegisterShader(c!("powerups/regen"));
    cgs.media.hastePuffShader = trap_R_RegisterShader(c!("hasteSmokePuff"));

    if mp_else!(cgs.gametype == GT_CTF || cgs.gametype == GT_1FCTF || cgs.gametype == GT_HARVESTER || cg_buildScript.integer != 0, cgs.gametype == GT_CTF || cg_buildScript.integer != 0) {
        cgs.media.redCubeModel = trap_R_RegisterModel(c!("models/powerups/orb/r_orb.md3"));
        cgs.media.blueCubeModel = trap_R_RegisterModel(c!("models/powerups/orb/b_orb.md3"));
        cgs.media.redCubeIcon = trap_R_RegisterShader(c!("icons/skull_red"));
        cgs.media.blueCubeIcon = trap_R_RegisterShader(c!("icons/skull_blue"));
    }

    if mp_else!(cgs.gametype == GT_CTF || cgs.gametype == GT_1FCTF || cgs.gametype == GT_HARVESTER || cg_buildScript.integer != 0, cgs.gametype == GT_CTF || cg_buildScript.integer != 0) {
        cgs.media.redFlagModel = trap_R_RegisterModel(c!("models/flags/r_flag.md3"));
        cgs.media.blueFlagModel = trap_R_RegisterModel(c!("models/flags/b_flag.md3"));
        cgs.media.redFlagShader[0] = trap_R_RegisterShaderNoMip(c!("icons/iconf_red1"));
        cgs.media.redFlagShader[1] = trap_R_RegisterShaderNoMip(c!("icons/iconf_red2"));
        cgs.media.redFlagShader[2] = trap_R_RegisterShaderNoMip(c!("icons/iconf_red3"));
        cgs.media.blueFlagShader[0] = trap_R_RegisterShaderNoMip(c!("icons/iconf_blu1"));
        cgs.media.blueFlagShader[1] = trap_R_RegisterShaderNoMip(c!("icons/iconf_blu2"));
        cgs.media.blueFlagShader[2] = trap_R_RegisterShaderNoMip(c!("icons/iconf_blu3"));
        #[cfg(missionpack)]
        {
            cgs.media.flagPoleModel = trap_R_RegisterModel(c!("models/flag2/flagpole.md3"));
            cgs.media.flagFlapModel = trap_R_RegisterModel(c!("models/flag2/flagflap3.md3"));

            cgs.media.redFlagFlapSkin = trap_R_RegisterSkin(c!("models/flag2/red.skin"));
            cgs.media.blueFlagFlapSkin = trap_R_RegisterSkin(c!("models/flag2/blue.skin"));
            cgs.media.neutralFlagFlapSkin = trap_R_RegisterSkin(c!("models/flag2/white.skin"));

            cgs.media.redFlagBaseModel = trap_R_RegisterModel(c!("models/mapobjects/flagbase/red_base.md3"));
            cgs.media.blueFlagBaseModel = trap_R_RegisterModel(c!("models/mapobjects/flagbase/blue_base.md3"));
            cgs.media.neutralFlagBaseModel = trap_R_RegisterModel(c!("models/mapobjects/flagbase/ntrl_base.md3"));
        }
    }

    #[cfg(missionpack)]
    {
        if cgs.gametype == GT_1FCTF || cg_buildScript.integer != 0 {
            cgs.media.neutralFlagModel = trap_R_RegisterModel(c!("models/flags/n_flag.md3"));
            cgs.media.flagShader[0] = trap_R_RegisterShaderNoMip(c!("icons/iconf_neutral1"));
            cgs.media.flagShader[1] = trap_R_RegisterShaderNoMip(c!("icons/iconf_red2"));
            cgs.media.flagShader[2] = trap_R_RegisterShaderNoMip(c!("icons/iconf_blu2"));
            cgs.media.flagShader[3] = trap_R_RegisterShaderNoMip(c!("icons/iconf_neutral3"));
        }

        if cgs.gametype == GT_OBELISK || cg_buildScript.integer != 0 {
            cgs.media.overloadBaseModel = trap_R_RegisterModel(c!("models/powerups/overload_base.md3"));
            cgs.media.overloadTargetModel = trap_R_RegisterModel(c!("models/powerups/overload_target.md3"));
            cgs.media.overloadLightsModel = trap_R_RegisterModel(c!("models/powerups/overload_lights.md3"));
            cgs.media.overloadEnergyModel = trap_R_RegisterModel(c!("models/powerups/overload_energy.md3"));
        }

        if cgs.gametype == GT_HARVESTER || cg_buildScript.integer != 0 {
            cgs.media.harvesterModel = trap_R_RegisterModel(c!("models/powerups/harvester/harvester.md3"));
            cgs.media.harvesterRedSkin = trap_R_RegisterSkin(c!("models/powerups/harvester/red.skin"));
            cgs.media.harvesterBlueSkin = trap_R_RegisterSkin(c!("models/powerups/harvester/blue.skin"));
            cgs.media.harvesterNeutralModel = trap_R_RegisterModel(c!("models/powerups/obelisk/obelisk.md3"));
        }

        cgs.media.redKamikazeShader = trap_R_RegisterShader(c!("models/weaphits/kamikred"));
        cgs.media.dustPuffShader = trap_R_RegisterShader(c!("hasteSmokePuff"));
    }

    if cgs.gametype >= GT_TEAM || cg_buildScript.integer != 0 {
        cgs.media.friendShader = trap_R_RegisterShader(c!("sprites/foe"));
        cgs.media.redQuadShader = trap_R_RegisterShader(c!("powerups/blueflag"));
        cgs.media.teamStatusBar = trap_R_RegisterShader(c!("gfx/2d/colorbar.tga"));
        #[cfg(missionpack)]
        {
            cgs.media.blueKamikazeShader = trap_R_RegisterShader(c!("models/weaphits/kamikblu"));
        }
    }

    cgs.media.armorModel = trap_R_RegisterModel(c!("models/powerups/armor/armor_yel.md3"));
    cgs.media.armorIcon = trap_R_RegisterShaderNoMip(c!("icons/iconr_yellow"));

    cgs.media.machinegunBrassModel = trap_R_RegisterModel(c!("models/weapons2/shells/m_shell.md3"));
    cgs.media.shotgunBrassModel = trap_R_RegisterModel(c!("models/weapons2/shells/s_shell.md3"));

    cgs.media.gibAbdomen = trap_R_RegisterModel(c!("models/gibs/abdomen.md3"));
    cgs.media.gibArm = trap_R_RegisterModel(c!("models/gibs/arm.md3"));
    cgs.media.gibChest = trap_R_RegisterModel(c!("models/gibs/chest.md3"));
    cgs.media.gibFist = trap_R_RegisterModel(c!("models/gibs/fist.md3"));
    cgs.media.gibFoot = trap_R_RegisterModel(c!("models/gibs/foot.md3"));
    cgs.media.gibForearm = trap_R_RegisterModel(c!("models/gibs/forearm.md3"));
    cgs.media.gibIntestine = trap_R_RegisterModel(c!("models/gibs/intestine.md3"));
    cgs.media.gibLeg = trap_R_RegisterModel(c!("models/gibs/leg.md3"));
    cgs.media.gibSkull = trap_R_RegisterModel(c!("models/gibs/skull.md3"));
    cgs.media.gibBrain = trap_R_RegisterModel(c!("models/gibs/brain.md3"));

    cgs.media.smoke2 = trap_R_RegisterModel(c!("models/weapons2/shells/s_shell.md3"));

    cgs.media.balloonShader = trap_R_RegisterShader(c!("sprites/balloon3"));

    cgs.media.bloodExplosionShader = trap_R_RegisterShader(c!("bloodExplosion"));

    cgs.media.bulletFlashModel = trap_R_RegisterModel(c!("models/weaphits/bullet.md3"));
    cgs.media.ringFlashModel = trap_R_RegisterModel(c!("models/weaphits/ring02.md3"));
    cgs.media.dishFlashModel = trap_R_RegisterModel(c!("models/weaphits/boom01.md3"));
    #[cfg(missionpack)]
    {
        cgs.media.teleportEffectModel = trap_R_RegisterModel(c!("models/powerups/pop.md3"));
    }
    #[cfg(not(missionpack))]
    {
        cgs.media.teleportEffectModel = trap_R_RegisterModel(c!("models/misc/telep.md3"));
        cgs.media.teleportEffectShader = trap_R_RegisterShader(c!("teleportEffect"));
    }
    #[cfg(missionpack)]
    {
        cgs.media.kamikazeEffectModel = trap_R_RegisterModel(c!("models/weaphits/kamboom2.md3"));
        cgs.media.kamikazeShockWave = trap_R_RegisterModel(c!("models/weaphits/kamwave.md3"));
        cgs.media.kamikazeHeadModel = trap_R_RegisterModel(c!("models/powerups/kamikazi.md3"));
        cgs.media.kamikazeHeadTrail = trap_R_RegisterModel(c!("models/powerups/trailtest.md3"));
        cgs.media.guardPowerupModel = trap_R_RegisterModel(c!("models/powerups/guard_player.md3"));
        cgs.media.scoutPowerupModel = trap_R_RegisterModel(c!("models/powerups/scout_player.md3"));
        cgs.media.doublerPowerupModel = trap_R_RegisterModel(c!("models/powerups/doubler_player.md3"));
        cgs.media.ammoRegenPowerupModel = trap_R_RegisterModel(c!("models/powerups/ammo_player.md3"));
        cgs.media.invulnerabilityImpactModel = trap_R_RegisterModel(c!("models/powerups/shield/impact.md3"));
        cgs.media.invulnerabilityJuicedModel = trap_R_RegisterModel(c!("models/powerups/shield/juicer.md3"));
        cgs.media.medkitUsageModel = trap_R_RegisterModel(c!("models/powerups/regen.md3"));
        cgs.media.heartShader = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/selectedhealth.tga"));

    }

    cgs.media.invulnerabilityPowerupModel = trap_R_RegisterModel(c!("models/powerups/shield/shield.md3"));
    cgs.media.medalImpressive = trap_R_RegisterShaderNoMip(c!("medal_impressive"));
    cgs.media.medalExcellent = trap_R_RegisterShaderNoMip(c!("medal_excellent"));
    cgs.media.medalGauntlet = trap_R_RegisterShaderNoMip(c!("medal_gauntlet"));
    cgs.media.medalDefend = trap_R_RegisterShaderNoMip(c!("medal_defend"));
    cgs.media.medalAssist = trap_R_RegisterShaderNoMip(c!("medal_assist"));
    cgs.media.medalCapture = trap_R_RegisterShaderNoMip(c!("medal_capture"));

    std::ptr::write_bytes(addr_of_mut!(cg_items), 0, 1);
    std::ptr::write_bytes(addr_of_mut!(cg_weapons), 0, 1);

    // only register the items that the server says we need
    // (a strcpy in the C: see the module comment)
    Q_strncpyz(items.as_mut_ptr(), CG_ConfigString(CS_ITEMS as c_int), items.len() as c_int);

    let mut i: c_int = 1;
    while i < bg_numItems {
        if items[i as usize] == b'1' as c_char || cg_buildScript.integer != 0 {
            CG_LoadingItem(i);
            CG_RegisterItemVisuals(i);
        }
        i += 1;
    }

    // wall marks
    cgs.media.bulletMarkShader = trap_R_RegisterShader(c!("gfx/damage/bullet_mrk"));
    cgs.media.burnMarkShader = trap_R_RegisterShader(c!("gfx/damage/burn_med_mrk"));
    cgs.media.holeMarkShader = trap_R_RegisterShader(c!("gfx/damage/hole_lg_mrk"));
    cgs.media.energyMarkShader = trap_R_RegisterShader(c!("gfx/damage/plasma_mrk"));
    cgs.media.shadowMarkShader = trap_R_RegisterShader(c!("markShadow"));
    cgs.media.wakeMarkShader = trap_R_RegisterShader(c!("wake"));
    cgs.media.bloodMarkShader = trap_R_RegisterShader(c!("bloodMark"));

    // register the inline models
    cgs.numInlineModels = trap_CM_NumInlineModels();
    let mut i: c_int = 1;
    while i < cgs.numInlineModels {
        let mut name = [0 as c_char; 10];
        let mut mins: vec3_t = [0.0; 3];
        let mut maxs: vec3_t = [0.0; 3];

        Com_sprintf(name.as_mut_ptr(), name.len() as c_int, c!("*%i"), i);
        cgs.inlineDrawModel[i as usize] = trap_R_RegisterModel(name.as_ptr());
        trap_R_ModelBounds(cgs.inlineDrawModel[i as usize], mins.as_mut_ptr(), maxs.as_mut_ptr());
        for j in 0..3 {
            cgs.inlineModelMidpoints[i as usize][j] =
                (mins[j] as f64 + 0.5 * (maxs[j] - mins[j]) as f64) as f32;
        }
        i += 1;
    }

    // register all the server specified models
    for i in 1..MAX_MODELS as c_int {
        let modelName = CG_ConfigString(CS_MODELS as c_int + i);
        if *modelName == 0 {
            break;
        }
        cgs.gameModels[i as usize] = trap_R_RegisterModel(modelName);
    }

    #[cfg(missionpack)]
    {
        // new stuff
        cgs.media.patrolShader = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/patrol.tga"));
        cgs.media.assaultShader = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/assault.tga"));
        cgs.media.campShader = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/camp.tga"));
        cgs.media.followShader = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/follow.tga"));
        cgs.media.defendShader = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/defend.tga"));
        cgs.media.teamLeaderShader = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/team_leader.tga"));
        cgs.media.retrieveShader = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/retrieve.tga"));
        cgs.media.escortShader = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/escort.tga"));
        cgs.media.cursor = trap_R_RegisterShaderNoMip(c!("menu/art/3_cursor2"));
        cgs.media.sizeCursor = trap_R_RegisterShaderNoMip(c!("ui/assets/sizecursor.tga"));
        cgs.media.selectCursor = trap_R_RegisterShaderNoMip(c!("ui/assets/selectcursor.tga"));
        cgs.media.flagShaders[0] = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/flag_in_base.tga"));
        cgs.media.flagShaders[1] = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/flag_capture.tga"));
        cgs.media.flagShaders[2] = trap_R_RegisterShaderNoMip(c!("ui/assets/statusbar/flag_missing.tga"));

        trap_R_RegisterModel(c!("models/players/james/lower.md3"));
        trap_R_RegisterModel(c!("models/players/james/upper.md3"));
        trap_R_RegisterModel(c!("models/players/heads/james/james.md3"));

        trap_R_RegisterModel(c!("models/players/janet/lower.md3"));
        trap_R_RegisterModel(c!("models/players/janet/upper.md3"));
        trap_R_RegisterModel(c!("models/players/heads/janet/janet.md3"));

    }
    CG_ClearParticles();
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
#[no_mangle]
pub unsafe extern "C" fn CG_BuildSpectatorString() {
    cg.spectatorList[0] = 0;
    for i in 0..MAX_CLIENTS as usize {
        if cgs.clientinfo[i].infoValid != 0 && cgs.clientinfo[i].team == TEAM_SPECTATOR {
            Q_strcat(
                cg.spectatorList.as_mut_ptr(),
                cg.spectatorList.len() as c_int,
                va(c!("%s     "), cgs.clientinfo[i].name.as_ptr()),
            );
        }
    }
    let i = strlen(cg.spectatorList.as_ptr()) as c_int;
    if i != cg.spectatorLen {
        cg.spectatorLen = i;
        cg.spectatorWidth = -1.0;
    }
}

/// CG_RegisterClients
unsafe fn CG_RegisterClients() {
    CG_LoadingClient(cg.clientNum);
    CG_NewClientInfo(cg.clientNum);

    for i in 0..MAX_CLIENTS as c_int {
        if cg.clientNum == i {
            continue;
        }

        let clientInfo = CG_ConfigString(CS_PLAYERS as c_int + i);
        if *clientInfo == 0 {
            continue;
        }
        CG_LoadingClient(i);
        CG_NewClientInfo(i);
    }
    CG_BuildSpectatorString();
}

//===========================================================================

/// CG_ConfigString
#[no_mangle]
pub unsafe extern "C" fn CG_ConfigString(index: c_int) -> *const c_char {
    if index < 0 || index >= MAX_CONFIGSTRINGS as c_int {
        CG_Error(c!("CG_ConfigString: bad index: %i"), index);
    }
    (addr_of!(cgs.gameState.stringData) as *const c_char)
        .offset(*(addr_of!(cgs.gameState.stringOffsets) as *const c_int).offset(index as isize) as isize)
}

//==================================================================

/// CG_StartMusic
#[no_mangle]
pub unsafe extern "C" fn CG_StartMusic() {
    let mut parm1 = [0 as c_char; MAX_QPATH as usize];
    let mut parm2 = [0 as c_char; MAX_QPATH as usize];

    // start the background music
    let mut s = CG_ConfigString(CS_MUSIC as c_int) as *mut c_char;
    Q_strncpyz(parm1.as_mut_ptr(), COM_Parse(&mut s), parm1.len() as c_int);
    Q_strncpyz(parm2.as_mut_ptr(), COM_Parse(&mut s), parm2.len() as c_int);

    trap_S_StartBackgroundTrack(parm1.as_ptr(), parm2.as_ptr());
}

#[cfg(missionpack)]
pub use mp::*;

#[cfg(missionpack)]
mod mp {
    use super::*;

    static mut CG_GetMenuBuffer_buf: [c_char; MAX_MENUFILE as usize] = [0; MAX_MENUFILE as usize];

    #[no_mangle]
    pub unsafe extern "C" fn CG_GetMenuBuffer(filename: *const c_char) -> *mut c_char {
        let mut f: fileHandle_t = 0;
        let buf = addr_of_mut!(CG_GetMenuBuffer_buf) as *mut c_char;

        let len = trap_FS_FOpenFile(filename, &mut f, FS_READ);
        if f == 0 {
            trap_Print(va(c!("^1menu file not found: %s, using default\n"), filename));
            return null_mut();
        }
        if len >= MAX_MENUFILE as c_int {
            trap_Print(va(
                c!("^1menu file too large: %s is %i, max allowed is %i"),
                filename,
                len,
                MAX_MENUFILE as c_int,
            ));
            trap_FS_FCloseFile(f);
            return null_mut();
        }

        trap_FS_Read(buf as *mut c_void, len, f);
        *buf.offset(len as isize) = 0;
        trap_FS_FCloseFile(f);

        buf
    }

    //
    // ==============================
    // new hud stuff ( mission pack )
    // ==============================
    //
    #[no_mangle]
    pub unsafe extern "C" fn CG_Asset_Parse(handle: c_int) -> qboolean {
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
                (cgDC.registerFont.unwrap())(tempStr, pointSize, &mut cgDC.Assets.textFont);
                continue;
            }

            // smallFont
            if is(&token, c!("smallFont")) {
                let mut pointSize: c_int = 0;
                if PC_String_Parse(handle, &mut tempStr) == 0 || PC_Int_Parse(handle, &mut pointSize) == 0 {
                    return qfalse;
                }
                (cgDC.registerFont.unwrap())(tempStr, pointSize, &mut cgDC.Assets.smallFont);
                continue;
            }

            // font
            if is(&token, c!("bigfont")) {
                let mut pointSize: c_int = 0;
                if PC_String_Parse(handle, &mut tempStr) == 0 || PC_Int_Parse(handle, &mut pointSize) == 0 {
                    return qfalse;
                }
                (cgDC.registerFont.unwrap())(tempStr, pointSize, &mut cgDC.Assets.bigFont);
                continue;
            }

            // gradientbar
            if is(&token, c!("gradientbar")) {
                if PC_String_Parse(handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cgDC.Assets.gradientBar = trap_R_RegisterShaderNoMip(tempStr);
                continue;
            }

            // enterMenuSound
            if is(&token, c!("menuEnterSound")) {
                if PC_String_Parse(handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cgDC.Assets.menuEnterSound = trap_S_RegisterSound(tempStr, qfalse);
                continue;
            }

            // exitMenuSound
            if is(&token, c!("menuExitSound")) {
                if PC_String_Parse(handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cgDC.Assets.menuExitSound = trap_S_RegisterSound(tempStr, qfalse);
                continue;
            }

            // itemFocusSound
            if is(&token, c!("itemFocusSound")) {
                if PC_String_Parse(handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cgDC.Assets.itemFocusSound = trap_S_RegisterSound(tempStr, qfalse);
                continue;
            }

            // menuBuzzSound
            if is(&token, c!("menuBuzzSound")) {
                if PC_String_Parse(handle, &mut tempStr) == 0 {
                    return qfalse;
                }
                cgDC.Assets.menuBuzzSound = trap_S_RegisterSound(tempStr, qfalse);
                continue;
            }

            if is(&token, c!("cursor")) {
                if PC_String_Parse(handle, &mut cgDC.Assets.cursorStr) == 0 {
                    return qfalse;
                }
                cgDC.Assets.cursor = trap_R_RegisterShaderNoMip(cgDC.Assets.cursorStr);
                continue;
            }

            if is(&token, c!("fadeClamp")) {
                if PC_Float_Parse(handle, &mut cgDC.Assets.fadeClamp) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c!("fadeCycle")) {
                if PC_Int_Parse(handle, &mut cgDC.Assets.fadeCycle) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c!("fadeAmount")) {
                if PC_Float_Parse(handle, &mut cgDC.Assets.fadeAmount) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c!("shadowX")) {
                if PC_Float_Parse(handle, &mut cgDC.Assets.shadowX) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c!("shadowY")) {
                if PC_Float_Parse(handle, &mut cgDC.Assets.shadowY) == 0 {
                    return qfalse;
                }
                continue;
            }

            if is(&token, c!("shadowColor")) {
                if PC_Color_Parse(handle, &mut cgDC.Assets.shadowColor) == 0 {
                    return qfalse;
                }
                cgDC.Assets.shadowFadeClamp = cgDC.Assets.shadowColor[3];
                continue;
            }
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn CG_ParseMenu(menuFile: *const c_char) {
        let mut token: pc_token_t = std::mem::zeroed();

        let mut handle = trap_PC_LoadSource(menuFile);
        if handle == 0 {
            handle = trap_PC_LoadSource(c!("ui/testhud.menu"));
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
                if CG_Asset_Parse(handle) != 0 {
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

    #[no_mangle]
    pub unsafe extern "C" fn CG_Load_Menu(p: *mut *mut c_char) -> qboolean {
        let mut token = COM_ParseExt(p, qtrue as c_int);

        if *token != b'{' as c_char {
            return qfalse;
        }

        loop {
            token = COM_ParseExt(p, qtrue as c_int);

            if Q_stricmp(token, c!("}")) == 0 {
                return qtrue;
            }

            if token.is_null() || *token == 0 {
                return qfalse;
            }

            CG_ParseMenu(token);
        }
    }

    static mut CG_LoadMenus_buf: [c_char; MAX_MENUDEFFILE as usize] = [0; MAX_MENUDEFFILE as usize];

    #[no_mangle]
    pub unsafe extern "C" fn CG_LoadMenus(menuFile: *const c_char) {
        let mut f: fileHandle_t = 0;
        let buf = addr_of_mut!(CG_LoadMenus_buf) as *mut c_char;

        let start = trap_Milliseconds();

        let mut len = trap_FS_FOpenFile(menuFile, &mut f, FS_READ);
        if f == 0 {
            trap_Error(va(c!("^3menu file not found: %s, using default\n"), menuFile));
            len = trap_FS_FOpenFile(c!("ui/hud.txt"), &mut f, FS_READ);
            if f == 0 {
                trap_Error(va(
                    c!("^1default menu file not found: ui/hud.txt, unable to continue!\n"),
                    menuFile,
                ));
            }
        }

        if len >= MAX_MENUDEFFILE as c_int {
            trap_Error(va(
                c!("^1menu file too large: %s is %i, max allowed is %i"),
                menuFile,
                len,
                MAX_MENUDEFFILE as c_int,
            ));
            trap_FS_FCloseFile(f);
            return;
        }

        trap_FS_Read(buf as *mut c_void, len, f);
        *buf.offset(len as isize) = 0;
        trap_FS_FCloseFile(f);

        COM_Compress(buf);

        Menu_Reset();

        let mut p = buf;

        loop {
            let token = COM_ParseExt(&mut p, qtrue as c_int);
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
                if CG_Load_Menu(&mut p) != 0 {
                    continue;
                } else {
                    break;
                }
            }
        }

        Com_Printf(c!("UI menu load time = %d milli seconds\n"), trap_Milliseconds().wrapping_sub(start));
    }

    unsafe extern "C" fn CG_OwnerDrawHandleKey(
        _ownerDraw: c_int,
        _flags: c_int,
        _special: *mut f32,
        _key: c_int,
    ) -> qboolean {
        qfalse
    }

    unsafe extern "C" fn CG_FeederCount(feederID: f32) -> c_int {
        let mut count = 0;
        if feederID == FEEDER_REDTEAM_LIST as f32 {
            for i in 0..cg.numScores.max(0) as usize {
                if cg.scores[i].team == TEAM_RED {
                    count += 1;
                }
            }
        } else if feederID == FEEDER_BLUETEAM_LIST as f32 {
            for i in 0..cg.numScores.max(0) as usize {
                if cg.scores[i].team == TEAM_BLUE {
                    count += 1;
                }
            }
        } else if feederID == FEEDER_SCOREBOARD as f32 {
            return cg.numScores;
        }
        count
    }

    #[no_mangle]
    pub unsafe extern "C" fn CG_SetScoreSelection(p: *mut c_void) {
        let menu = p as *mut menuDef_t;
        let ps = addr_of_mut!((*cg.snap).ps);
        let mut red = 0;
        let mut blue = 0;
        for i in 0..cg.numScores.max(0) {
            if cg.scores[i as usize].team == TEAM_RED {
                red += 1;
            } else if cg.scores[i as usize].team == TEAM_BLUE {
                blue += 1;
            }
            if (*ps).clientNum == cg.scores[i as usize].client {
                cg.selectedScore = i;
            }
        }

        if menu.is_null() {
            // just interested in setting the selected score
            return;
        }

        if cgs.gametype >= GT_TEAM {
            let mut feeder = FEEDER_REDTEAM_LIST as c_int;
            let mut i = red;
            if cg.scores[cg.selectedScore as usize].team == TEAM_BLUE {
                feeder = FEEDER_BLUETEAM_LIST as c_int;
                i = blue;
            }
            Menu_SetFeederSelection(menu, feeder, i, null_mut());
        } else {
            Menu_SetFeederSelection(menu, FEEDER_SCOREBOARD as c_int, cg.selectedScore, null_mut());
        }
    }

    // FIXME: might need to cache this info
    unsafe fn CG_InfoFromScoreIndex(index: c_int, team: c_int, scoreIndex: *mut c_int) -> *mut clientInfo_t {
        if cgs.gametype >= GT_TEAM {
            let mut count = 0;
            for i in 0..cg.numScores.max(0) {
                if cg.scores[i as usize].team as c_int == team {
                    if count == index {
                        *scoreIndex = i;
                        return addr_of_mut!(cgs.clientinfo[cg.scores[i as usize].client as usize]);
                    }
                    count += 1;
                }
            }
        }
        *scoreIndex = index;
        addr_of_mut!(cgs.clientinfo[cg.scores[index as usize].client as usize])
    }

    unsafe extern "C" fn CG_FeederItemText(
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

        let info = CG_InfoFromScoreIndex(index, team, &mut scoreIndex);
        let sp = addr_of_mut!(cg.scores[scoreIndex as usize]);

        if !info.is_null() && (*info).infoValid != 0 {
            match column {
                0 => {
                    let flag = |pw: powerup_t| (*info).powerups & (1 << pw) != 0;
                    let icon = |pw: powerup_t| {
                        let item = BG_FindItemForPowerup(pw);
                        cg_items[item.offset_from(addr_of_mut!(bg_itemlist) as *mut gitem_t) as usize].icon
                    };
                    if flag(PW_NEUTRALFLAG) {
                        *handle = icon(PW_NEUTRALFLAG);
                    } else if flag(PW_REDFLAG) {
                        *handle = icon(PW_REDFLAG);
                    } else if flag(PW_BLUEFLAG) {
                        *handle = icon(PW_BLUEFLAG);
                    } else {
                        if (*info).botSkill > 0 && (*info).botSkill <= 5 {
                            *handle = cgs.media.botSkillShaders[((*info).botSkill - 1) as usize];
                        } else if (*info).handicap < 100 {
                            return va(c!("%i"), (*info).handicap);
                        }
                    }
                }
                1 => {
                    if team == -1 {
                        return c!("");
                    } else {
                        *handle = CG_StatusHandle((*info).teamTask);
                    }
                }
                2 => {
                    // the shift wraps as x86's (see the module comment)
                    if (*cg.snap).ps.stats[STAT_CLIENTS_READY as usize] & 1i32.wrapping_shl((*sp).client as u32) != 0 {
                        return c!("Ready");
                    }
                    if team == -1 {
                        if cgs.gametype == GT_TOURNAMENT {
                            return va(c!("%i/%i"), (*info).wins, (*info).losses);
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
                4 => return va(c!("%i"), (*info).score),
                5 => return va(c!("%4i"), (*sp).time),
                6 => {
                    if (*sp).ping == -1 {
                        return c!("connecting");
                    }
                    return va(c!("%4i"), (*sp).ping);
                }
                _ => {}
            }
        }

        c!("")
    }

    unsafe extern "C" fn CG_FeederItemImage(_feederID: f32, _index: c_int) -> qhandle_t {
        0
    }

    unsafe extern "C" fn CG_FeederSelection(feederID: f32, index: c_int) {
        if cgs.gametype >= GT_TEAM {
            let team = if feederID == FEEDER_REDTEAM_LIST as f32 { TEAM_RED } else { TEAM_BLUE };
            let mut count = 0;
            for i in 0..cg.numScores.max(0) {
                if cg.scores[i as usize].team == team {
                    if index == count {
                        cg.selectedScore = i;
                    }
                    count += 1;
                }
            }
        } else {
            cg.selectedScore = index;
        }
    }

    unsafe extern "C" fn CG_Cvar_Get(cvar: *const c_char) -> f32 {
        let mut buff = [0 as c_char; 128];
        trap_Cvar_VariableStringBuffer(cvar, buff.as_mut_ptr(), buff.len() as c_int);
        atof(buff.as_ptr()) as f32
    }

    #[no_mangle]
    pub unsafe extern "C" fn CG_Text_PaintWithCursor(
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
        CG_Text_Paint(x, y, scale, color, text, 0.0, limit, style);
    }

    unsafe extern "C" fn CG_OwnerDrawWidth(ownerDraw: c_int, scale: f32) -> c_int {
        match ownerDraw {
            CG_GAME_TYPE => CG_Text_Width(CG_GameTypeString(), scale, 0),
            CG_GAME_STATUS => CG_Text_Width(CG_GetGameStatusText(), scale, 0),
            CG_KILLER => CG_Text_Width(CG_GetKillerText(), scale, 0),
            CG_RED_NAME => CG_Text_Width(cg_redTeamName.string.as_ptr(), scale, 0),
            CG_BLUE_NAME => CG_Text_Width(cg_blueTeamName.string.as_ptr(), scale, 0),
            _ => 0,
        }
    }

    unsafe extern "C" fn CG_PlayCinematic(name: *const c_char, x: f32, y: f32, w: f32, h: f32) -> c_int {
        trap_CIN_PlayCinematic(name, c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h), CIN_loop as c_int)
    }

    unsafe extern "C" fn CG_StopCinematic(handle: c_int) {
        trap_CIN_StopCinematic(handle);
    }

    unsafe extern "C" fn CG_DrawCinematic(handle: c_int, x: f32, y: f32, w: f32, h: f32) {
        trap_CIN_SetExtents(handle, c_ftoi(x), c_ftoi(y), c_ftoi(w), c_ftoi(h));
        trap_CIN_DrawCinematic(handle);
    }

    unsafe extern "C" fn CG_RunCinematicFrame(handle: c_int) {
        trap_CIN_RunCinematic(handle);
    }

    /// CG_LoadHudMenu
    #[no_mangle]
    pub unsafe extern "C" fn CG_LoadHudMenu() {
        let mut buff = [0 as c_char; 1024];

        cgDC.registerShaderNoMip = Some(trap_R_RegisterShaderNoMip);
        cgDC.setColor = Some(trap_R_SetColor);
        cgDC.drawHandlePic = Some(CG_DrawPic);
        cgDC.drawStretchPic = Some(trap_R_DrawStretchPic);
        cgDC.drawText = Some(CG_Text_Paint);
        cgDC.textWidth = Some(CG_Text_Width);
        cgDC.textHeight = Some(CG_Text_Height);
        cgDC.registerModel = Some(trap_R_RegisterModel);
        cgDC.modelBounds = Some(trap_R_ModelBounds);
        cgDC.fillRect = Some(CG_FillRect);
        cgDC.drawRect = Some(CG_DrawRect);
        cgDC.drawSides = Some(CG_DrawSides);
        cgDC.drawTopBottom = Some(CG_DrawTopBottom);
        cgDC.clearScene = Some(trap_R_ClearScene);
        cgDC.addRefEntityToScene = Some(trap_R_AddRefEntityToScene);
        cgDC.renderScene = Some(trap_R_RenderScene);
        cgDC.registerFont = Some(trap_R_RegisterFont);
        cgDC.ownerDrawItem = Some(CG_OwnerDraw);
        cgDC.getValue = Some(CG_GetValue);
        cgDC.ownerDrawVisible = Some(CG_OwnerDrawVisible);
        cgDC.runScript = Some(CG_RunMenuScript);
        cgDC.getTeamColor = Some(CG_GetTeamColor);
        cgDC.setCVar = Some(trap_Cvar_Set);
        cgDC.getCVarString = Some(trap_Cvar_VariableStringBuffer);
        cgDC.getCVarValue = Some(CG_Cvar_Get);
        cgDC.drawTextWithCursor = Some(CG_Text_PaintWithCursor);
        //cgDC.setOverstrikeMode = &trap_Key_SetOverstrikeMode;
        //cgDC.getOverstrikeMode = &trap_Key_GetOverstrikeMode;
        cgDC.startLocalSound = Some(trap_S_StartLocalSound);
        cgDC.ownerDrawHandleKey = Some(CG_OwnerDrawHandleKey);
        cgDC.feederCount = Some(CG_FeederCount);
        cgDC.feederItemImage = Some(CG_FeederItemImage);
        cgDC.feederItemText = Some(CG_FeederItemText);
        cgDC.feederSelection = Some(CG_FeederSelection);
        //cgDC.setBinding = &trap_Key_SetBinding;
        //cgDC.getBindingBuf = &trap_Key_GetBindingBuf;
        //cgDC.keynumToStringBuf = &trap_Key_KeynumToStringBuf;
        //cgDC.executeText = &trap_Cmd_ExecuteText;
        cgDC.Error = Some(std::mem::transmute(q_shared_h::Com_Error as unsafe extern "C" fn(c_int, *const c_char, ...) -> !));
        cgDC.Print = Some(q_shared_h::Com_Printf);
        cgDC.ownerDrawWidth = Some(CG_OwnerDrawWidth);
        //cgDC.Pause = &CG_Pause;
        cgDC.registerSound = Some(trap_S_RegisterSound);
        cgDC.startBackgroundTrack = Some(trap_S_StartBackgroundTrack);
        cgDC.stopBackgroundTrack = Some(trap_S_StopBackgroundTrack);
        cgDC.playCinematic = Some(CG_PlayCinematic);
        cgDC.stopCinematic = Some(CG_StopCinematic);
        cgDC.drawCinematic = Some(CG_DrawCinematic);
        cgDC.runCinematicFrame = Some(CG_RunCinematicFrame);

        Init_Display(addr_of_mut!(cgDC));

        Menu_Reset();

        trap_Cvar_VariableStringBuffer(c!("cg_hudFiles"), buff.as_mut_ptr(), buff.len() as c_int);
        let mut hudSet = buff.as_ptr();
        if *hudSet == 0 {
            hudSet = c!("ui/hud.txt");
        }

        CG_LoadMenus(hudSet);
    }

    /// CG_AssetCache
    #[no_mangle]
    pub unsafe extern "C" fn CG_AssetCache() {
        //if (Assets.textFont == NULL) {
        //  trap_R_RegisterFont("fonts/arial.ttf", 72, &Assets.textFont);
        //}
        //Assets.background = trap_R_RegisterShaderNoMip( ASSET_BACKGROUND );
        //Com_Printf("Menu Size: %i bytes\n", sizeof(Menus));
        cgDC.Assets.gradientBar = trap_R_RegisterShaderNoMip(ASSET_GRADIENTBAR.as_ptr() as *const c_char);
        cgDC.Assets.fxBasePic = trap_R_RegisterShaderNoMip(ART_FX_BASE.as_ptr() as *const c_char);
        cgDC.Assets.fxPic[0] = trap_R_RegisterShaderNoMip(ART_FX_RED.as_ptr() as *const c_char);
        cgDC.Assets.fxPic[1] = trap_R_RegisterShaderNoMip(ART_FX_YELLOW.as_ptr() as *const c_char);
        cgDC.Assets.fxPic[2] = trap_R_RegisterShaderNoMip(ART_FX_GREEN.as_ptr() as *const c_char);
        cgDC.Assets.fxPic[3] = trap_R_RegisterShaderNoMip(ART_FX_TEAL.as_ptr() as *const c_char);
        cgDC.Assets.fxPic[4] = trap_R_RegisterShaderNoMip(ART_FX_BLUE.as_ptr() as *const c_char);
        cgDC.Assets.fxPic[5] = trap_R_RegisterShaderNoMip(ART_FX_CYAN.as_ptr() as *const c_char);
        cgDC.Assets.fxPic[6] = trap_R_RegisterShaderNoMip(ART_FX_WHITE.as_ptr() as *const c_char);
        cgDC.Assets.scrollBar = trap_R_RegisterShaderNoMip(ASSET_SCROLLBAR.as_ptr() as *const c_char);
        cgDC.Assets.scrollBarArrowDown = trap_R_RegisterShaderNoMip(ASSET_SCROLLBAR_ARROWDOWN.as_ptr() as *const c_char);
        cgDC.Assets.scrollBarArrowUp = trap_R_RegisterShaderNoMip(ASSET_SCROLLBAR_ARROWUP.as_ptr() as *const c_char);
        cgDC.Assets.scrollBarArrowLeft = trap_R_RegisterShaderNoMip(ASSET_SCROLLBAR_ARROWLEFT.as_ptr() as *const c_char);
        cgDC.Assets.scrollBarArrowRight = trap_R_RegisterShaderNoMip(ASSET_SCROLLBAR_ARROWRIGHT.as_ptr() as *const c_char);
        cgDC.Assets.scrollBarThumb = trap_R_RegisterShaderNoMip(ASSET_SCROLL_THUMB.as_ptr() as *const c_char);
        cgDC.Assets.sliderBar = trap_R_RegisterShaderNoMip(ASSET_SLIDER_BAR.as_ptr() as *const c_char);
        cgDC.Assets.sliderThumb = trap_R_RegisterShaderNoMip(ASSET_SLIDER_THUMB.as_ptr() as *const c_char);
    }
}

/// CG_Init: called after every level change or subsystem restart. Will
/// perform callbacks to make the loading info screen update.
#[no_mangle]
pub unsafe extern "C" fn CG_Init(serverMessageNum: c_int, serverCommandSequence: c_int, clientNum: c_int) {
    // not in id's C: the QVM's rand() seed is 0 whenever the engine loads
    // it; a native module may stay loaded, so start the sequence again
    // (bg_lib.rs)
    srand(0);

    // clear everything
    std::ptr::write_bytes(addr_of_mut!(cgs), 0, 1);
    std::ptr::write_bytes(addr_of_mut!(cg), 0, 1);
    std::ptr::write_bytes(addr_of_mut!(cg_entities), 0, 1);
    std::ptr::write_bytes(addr_of_mut!(cg_weapons), 0, 1);
    std::ptr::write_bytes(addr_of_mut!(cg_items), 0, 1);

    cg.clientNum = clientNum;

    cgs.processedSnapshotNum = serverMessageNum;
    cgs.serverCommandSequence = serverCommandSequence;

    // load a few needed things before we do any screen updates
    cgs.media.charsetShader = trap_R_RegisterShader(c!("gfx/2d/bigchars"));
    cgs.media.whiteShader = trap_R_RegisterShader(c!("white"));
    cgs.media.charsetProp = trap_R_RegisterShaderNoMip(c!("menu/art/font1_prop.tga"));
    cgs.media.charsetPropGlow = trap_R_RegisterShaderNoMip(c!("menu/art/font1_prop_glo.tga"));
    cgs.media.charsetPropB = trap_R_RegisterShaderNoMip(c!("menu/art/font2_prop.tga"));

    CG_RegisterCvars();

    CG_InitConsoleCommands();

    cg.weaponSelect = WP_MACHINEGUN as c_int;

    cgs.blueflag = -1;
    cgs.redflag = -1; // For compatibily, default to unset for
    cgs.flagStatus = -1;
    // old servers

    // get the rendering configuration from the client system
    trap_GetGlconfig(&mut cgs.glconfig);
    cgs.screenXScale = (cgs.glconfig.vidWidth as f64 / 640.0) as f32;
    cgs.screenYScale = (cgs.glconfig.vidHeight as f64 / 480.0) as f32;

    // get the gamestate from the client system
    trap_GetGameState(&mut cgs.gameState);

    // check version
    let s = CG_ConfigString(CS_GAME_VERSION as c_int);
    if strcmp(s, GAME_VERSION.as_ptr() as *const c_char) != 0 {
        CG_Error(c!("Client/Server game mismatch: %s/%s"), GAME_VERSION.as_ptr() as *const c_char, s);
    }

    let s = CG_ConfigString(CS_LEVEL_START_TIME as c_int);
    cgs.levelStartTime = atoi(s);

    CG_ParseServerinfo();

    // load the new map
    CG_LoadingString(c!("collision map"));

    trap_CM_LoadMap(cgs.mapname.as_ptr());

    #[cfg(missionpack)]
    String_Init();

    cg.loading = qtrue; // force players to load instead of defer

    CG_LoadingString(c!("sounds"));

    CG_RegisterSounds();

    CG_LoadingString(c!("graphics"));

    CG_RegisterGraphics();

    CG_LoadingString(c!("clients"));

    CG_RegisterClients(); // if low on memory, some clients will be deferred

    #[cfg(missionpack)]
    {
        CG_AssetCache();
        CG_LoadHudMenu(); // load new hud stuff
    }

    cg.loading = qfalse; // future players will be deferred

    CG_InitLocalEntities();

    CG_InitMarkPolys();

    // remove the last loading update
    cg.infoScreenText[0] = 0;

    // Make sure we have update values (scores)
    CG_SetConfigValues();

    CG_StartMusic();

    CG_LoadingString(c!(""));

    #[cfg(missionpack)]
    CG_InitTeamChat();

    CG_ShaderStateChanged();

    trap_S_ClearLoopingSounds(qtrue);
}

/// CG_Shutdown: called before every level change or subsystem restart
#[no_mangle]
pub unsafe extern "C" fn CG_Shutdown() {
    // some mods may need to do cleanup work here,
    // like closing files or archiving session data
}

// CG_EventHandling
//  type 0 - no event handling
//       1 - team menu
//       2 - hud editor
#[cfg(not(missionpack))]
#[no_mangle]
pub unsafe extern "C" fn CG_EventHandling(_type_: c_int) {}

#[cfg(not(missionpack))]
#[no_mangle]
pub unsafe extern "C" fn CG_KeyEvent(_key: c_int, _down: qboolean) {}

#[cfg(not(missionpack))]
#[no_mangle]
pub unsafe extern "C" fn CG_MouseEvent(_x: c_int, _y: c_int) {}
