//! cg_main.c: not ported yet. The C file is compiled into the module (build.rs,
//! `C_FILES`); these are the functions and globals it defines that the
//! headers declare (bindgen, from cg_local.h), for the Rust modules to call.
//! Porting the file replaces this module with the port.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

unsafe extern "C" {
    pub static mut cgs: cgs_t;
    pub static mut cg: cg_t;
    pub static mut cg_entities: [centity_t; 1024usize];
    pub static mut cg_weapons: [weaponInfo_t; 16usize];
    pub static mut cg_items: [itemInfo_t; 256usize];
    pub static mut cg_centertime: vmCvar_t;
    pub static mut cg_runpitch: vmCvar_t;
    pub static mut cg_runroll: vmCvar_t;
    pub static mut cg_bobup: vmCvar_t;
    pub static mut cg_bobpitch: vmCvar_t;
    pub static mut cg_bobroll: vmCvar_t;
    pub static mut cg_swingSpeed: vmCvar_t;
    pub static mut cg_shadows: vmCvar_t;
    pub static mut cg_gibs: vmCvar_t;
    pub static mut cg_drawTimer: vmCvar_t;
    pub static mut cg_drawFPS: vmCvar_t;
    pub static mut cg_drawSnapshot: vmCvar_t;
    pub static mut cg_draw3dIcons: vmCvar_t;
    pub static mut cg_drawIcons: vmCvar_t;
    pub static mut cg_drawAmmoWarning: vmCvar_t;
    pub static mut cg_drawCrosshair: vmCvar_t;
    pub static mut cg_drawCrosshairNames: vmCvar_t;
    pub static mut cg_drawRewards: vmCvar_t;
    pub static mut cg_drawTeamOverlay: vmCvar_t;
    pub static mut cg_teamOverlayUserinfo: vmCvar_t;
    pub static mut cg_crosshairX: vmCvar_t;
    pub static mut cg_crosshairY: vmCvar_t;
    pub static mut cg_crosshairSize: vmCvar_t;
    pub static mut cg_crosshairHealth: vmCvar_t;
    pub static mut cg_drawStatus: vmCvar_t;
    pub static mut cg_draw2D: vmCvar_t;
    pub static mut cg_animSpeed: vmCvar_t;
    pub static mut cg_debugAnim: vmCvar_t;
    pub static mut cg_debugPosition: vmCvar_t;
    pub static mut cg_debugEvents: vmCvar_t;
    pub static mut cg_railTrailTime: vmCvar_t;
    pub static mut cg_errorDecay: vmCvar_t;
    pub static mut cg_nopredict: vmCvar_t;
    pub static mut cg_noPlayerAnims: vmCvar_t;
    pub static mut cg_showmiss: vmCvar_t;
    pub static mut cg_footsteps: vmCvar_t;
    pub static mut cg_addMarks: vmCvar_t;
    pub static mut cg_brassTime: vmCvar_t;
    pub static mut cg_gun_frame: vmCvar_t;
    pub static mut cg_gun_x: vmCvar_t;
    pub static mut cg_gun_y: vmCvar_t;
    pub static mut cg_gun_z: vmCvar_t;
    pub static mut cg_drawGun: vmCvar_t;
    pub static mut cg_viewsize: vmCvar_t;
    pub static mut cg_tracerChance: vmCvar_t;
    pub static mut cg_tracerWidth: vmCvar_t;
    pub static mut cg_tracerLength: vmCvar_t;
    pub static mut cg_autoswitch: vmCvar_t;
    pub static mut cg_ignore: vmCvar_t;
    pub static mut cg_simpleItems: vmCvar_t;
    pub static mut cg_fov: vmCvar_t;
    pub static mut cg_zoomFov: vmCvar_t;
    pub static mut cg_thirdPersonRange: vmCvar_t;
    pub static mut cg_thirdPersonAngle: vmCvar_t;
    pub static mut cg_thirdPerson: vmCvar_t;
    pub static mut cg_stereoSeparation: vmCvar_t;
    pub static mut cg_lagometer: vmCvar_t;
    pub static mut cg_drawAttacker: vmCvar_t;
    pub static mut cg_synchronousClients: vmCvar_t;
    pub static mut cg_teamChatTime: vmCvar_t;
    pub static mut cg_teamChatHeight: vmCvar_t;
    pub static mut cg_stats: vmCvar_t;
    pub static mut cg_forceModel: vmCvar_t;
    pub static mut cg_buildScript: vmCvar_t;
    pub static mut cg_paused: vmCvar_t;
    pub static mut cg_blood: vmCvar_t;
    pub static mut cg_predictItems: vmCvar_t;
    pub static mut cg_deferPlayers: vmCvar_t;
    pub static mut cg_drawFriend: vmCvar_t;
    pub static mut cg_teamChatsOnly: vmCvar_t;
    pub static mut cg_noVoiceChats: vmCvar_t;
    pub static mut cg_noVoiceText: vmCvar_t;
    pub static mut cg_scorePlum: vmCvar_t;
    pub static mut cg_smoothClients: vmCvar_t;
    pub static mut pmove_fixed: vmCvar_t;
    pub static mut pmove_msec: vmCvar_t;
    ///extern	vmCvar_t		cg_pmove_fixed;
    pub static mut cg_cameraOrbit: vmCvar_t;
    pub static mut cg_cameraOrbitDelay: vmCvar_t;
    pub static mut cg_timescaleFadeEnd: vmCvar_t;
    pub static mut cg_timescaleFadeSpeed: vmCvar_t;
    pub static mut cg_timescale: vmCvar_t;
    pub static mut cg_cameraMode: vmCvar_t;
    pub static mut cg_smallFont: vmCvar_t;
    pub static mut cg_bigFont: vmCvar_t;
    pub static mut cg_noTaunt: vmCvar_t;
    pub static mut cg_noProjectileTrail: vmCvar_t;
    pub static mut cg_oldRail: vmCvar_t;
    pub static mut cg_oldRocket: vmCvar_t;
    pub static mut cg_oldPlasma: vmCvar_t;
    pub static mut cg_trueLightning: vmCvar_t;
    #[cfg(missionpack)]
    pub static mut cg_redTeamName: vmCvar_t;
    #[cfg(missionpack)]
    pub static mut cg_blueTeamName: vmCvar_t;
    #[cfg(missionpack)]
    pub static mut cg_currentSelectedPlayer: vmCvar_t;
    #[cfg(missionpack)]
    pub static mut cg_currentSelectedPlayerName: vmCvar_t;
    #[cfg(missionpack)]
    pub static mut cg_singlePlayer: vmCvar_t;
    #[cfg(missionpack)]
    pub static mut cg_enableDust: vmCvar_t;
    #[cfg(missionpack)]
    pub static mut cg_enableBreath: vmCvar_t;
    #[cfg(missionpack)]
    pub static mut cg_singlePlayerActive: vmCvar_t;
    #[cfg(missionpack)]
    pub static mut cg_recordSPDemo: vmCvar_t;
    #[cfg(missionpack)]
    pub static mut cg_recordSPDemoName: vmCvar_t;
    #[cfg(missionpack)]
    pub static mut cg_obeliskRespawnDelay: vmCvar_t;
    /// cg_main.c
    ///
    pub fn CG_ConfigString(index: c_int) -> *const c_char;
    pub fn CG_Argv(arg: c_int) -> *const c_char;
    pub fn CG_Printf(msg: *const c_char, ...);
    pub fn CG_Error(msg: *const c_char, ...);
    pub fn CG_StartMusic();
    pub fn CG_UpdateCvars();
    pub fn CG_CrosshairPlayer() -> c_int;
    pub fn CG_LastAttacker() -> c_int;
    pub fn CG_LoadMenus(menuFile: *const c_char);
    pub fn CG_KeyEvent(key: c_int, down: qboolean);
    pub fn CG_MouseEvent(x: c_int, y: c_int);
    pub fn CG_EventHandling(type_: c_int);
    pub fn CG_SetScoreSelection(menu: *mut c_void);
    pub fn CG_BuildSpectatorString();
}

// The C's vmMain, renamed by build.rs (-DvmMain=vmMain_c) so that the
// module's exported entry point is this Rust one: the cdylib exports only
// Rust's #[no_mangle] symbols.
unsafe extern "C" {
    fn vmMain_c(
        command: c_int, arg0: c_int, arg1: c_int, arg2: c_int, arg3: c_int, arg4: c_int, arg5: c_int,
        arg6: c_int, arg7: c_int, arg8: c_int, arg9: c_int, arg10: c_int, arg11: c_int,
    ) -> isize;
}

#[no_mangle]
pub unsafe extern "C" fn vmMain(
    command: c_int, arg0: c_int, arg1: c_int, arg2: c_int, arg3: c_int, arg4: c_int, arg5: c_int, arg6: c_int,
    arg7: c_int, arg8: c_int, arg9: c_int, arg10: c_int, arg11: c_int,
) -> isize {
    vmMain_c(command, arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11)
}
