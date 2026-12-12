//! cg_local.h: generated from code/cgame/cg_local.h with bindgen 0.73 (once, then
//! kept here as source), so the layouts are the C's. C enums are `c_int` constants. Where baseq3 and
//! missionpack differ, the items carry `#[cfg(missionpack)]`.
//! The functions and globals it declares are in the module of the C file
//! that defines them (cg_main.rs, cg_draw.rs, ...).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
// A C header's vocabulary (numbers the data files and protocol use):
// kept whole, used or not.
#![allow(dead_code)]

use super::*;

#[cfg(missionpack)]
pub const CG_FONT_THRESHOLD: f64 = 0.1;
pub const POWERUP_BLINKS: i32 = 5;
pub const POWERUP_BLINK_TIME: i32 = 1000;
pub const FADE_TIME: i32 = 200;
pub const PULSE_TIME: i32 = 200;
pub const DAMAGE_DEFLECT_TIME: i32 = 100;
pub const DAMAGE_RETURN_TIME: i32 = 400;
pub const DAMAGE_TIME: i32 = 500;
pub const LAND_DEFLECT_TIME: i32 = 150;
pub const LAND_RETURN_TIME: i32 = 300;
pub const STEP_TIME: i32 = 200;
pub const DUCK_TIME: i32 = 100;
pub const PAIN_TWITCH_TIME: i32 = 200;
pub const WEAPON_SELECT_TIME: i32 = 1400;
pub const ITEM_SCALEUP_TIME: i32 = 1000;
pub const ZOOM_TIME: i32 = 150;
pub const ITEM_BLOB_TIME: i32 = 200;
pub const MUZZLE_FLASH_TIME: i32 = 20;
pub const SINK_TIME: i32 = 1000;
pub const ATTACKER_HEAD_TIME: i32 = 10000;
pub const REWARD_TIME: i32 = 3000;
pub const PULSE_SCALE: f32 = 1.5;
pub const MAX_STEP_CHANGE: i32 = 32;
pub const MAX_VERTS_ON_POLY: i32 = 10;
pub const MAX_MARK_POLYS: i32 = 256;
pub const STAT_MINUS: i32 = 10;
pub const ICON_SIZE: i32 = 48;
pub const CHAR_WIDTH: i32 = 32;
pub const CHAR_HEIGHT: i32 = 48;
pub const TEXT_ICON_SPACE: i32 = 4;
pub const TEAMCHAT_WIDTH: i32 = 80;
pub const TEAMCHAT_HEIGHT: i32 = 8;
pub const GIANT_WIDTH: i32 = 32;
pub const GIANT_HEIGHT: i32 = 48;
pub const NUM_CROSSHAIRS: i32 = 10;
pub const TEAM_OVERLAY_MAXNAME_WIDTH: i32 = 12;
pub const TEAM_OVERLAY_MAXLOCATION_WIDTH: i32 = 16;
pub const DEFAULT_MODEL: &CStr = c"sarge";
#[cfg(not(missionpack))]
pub const DEFAULT_TEAM_MODEL: &CStr = c"sarge";
#[cfg(not(missionpack))]
pub const DEFAULT_TEAM_HEAD: &CStr = c"sarge";
#[cfg(missionpack)]
pub const DEFAULT_TEAM_MODEL: &CStr = c"james";
#[cfg(missionpack)]
pub const DEFAULT_TEAM_HEAD: &CStr = c"*james";
pub const DEFAULT_REDTEAM_NAME: &CStr = c"Stroggs";
pub const DEFAULT_BLUETEAM_NAME: &CStr = c"Pagans";
pub const MAX_CUSTOM_SOUNDS: i32 = 32;
pub const MAX_SKULLTRAIL: i32 = 10;
pub const MAX_REWARDSTACK: i32 = 10;
pub const MAX_SOUNDBUFFER: i32 = 20;
pub const MAX_PREDICTED_EVENTS: i32 = 16;
pub const FOOTSTEP_NORMAL: footstep_t = 0;
pub const FOOTSTEP_BOOT: footstep_t = 1;
pub const FOOTSTEP_FLESH: footstep_t = 2;
pub const FOOTSTEP_MECH: footstep_t = 3;
pub const FOOTSTEP_ENERGY: footstep_t = 4;
pub const FOOTSTEP_METAL: footstep_t = 5;
pub const FOOTSTEP_SPLASH: footstep_t = 6;
pub const FOOTSTEP_TOTAL: footstep_t = 7;
pub type footstep_t = c_int;
pub const IMPACTSOUND_DEFAULT: impactSound_t = 0;
pub const IMPACTSOUND_METAL: impactSound_t = 1;
pub const IMPACTSOUND_FLESH: impactSound_t = 2;
pub type impactSound_t = c_int;
q3zero::zeroable! {
/// when changing animation, set animationTime to frameTime + lerping time
/// The current lerp will finish out, then it will lerp to the new animation
#[repr(C)]
#[derive(Copy, Clone)]
pub struct lerpFrame_t {
    pub oldFrame: c_int,
    /// time when ->oldFrame was exactly on
    pub oldFrameTime: c_int,
    pub frame: c_int,
    /// time when ->frame will be exactly on
    pub frameTime: c_int,
    pub backlerp: f32,
    pub yawAngle: f32,
    pub yawing: qboolean,
    pub pitchAngle: f32,
    pub pitching: qboolean,
    /// may include ANIM_TOGGLEBIT
    pub animationNumber: c_int,
    /// in the clientInfo_t's animations
    pub animation: Idx,
    /// time when the first frame of the animation will be exact
    pub animationTime: c_int,
}
}
q3zero::zeroable! {
#[repr(C)]
#[derive(Copy, Clone)]
pub struct playerEntity_t {
    pub legs: lerpFrame_t,
    pub torso: lerpFrame_t,
    pub flag: lerpFrame_t,
    pub painTime: c_int,
    /// flip from 0 to 1
    pub painDirection: c_int,
    pub lightningFiring: c_int,
    /// railgun trail spawning
    pub railgunImpact: vec3_t,
    pub railgunFlash: qboolean,
    /// machinegun spinning
    pub barrelAngle: f32,
    pub barrelTime: c_int,
    pub barrelSpinning: qboolean,
}
}
q3zero::zeroable! {
/// centity_t have a direct corespondence with gentity_t in the game, but
/// only the entityState_t is directly communicated to the cgame
#[repr(C)]
#[derive(Copy, Clone)]
pub struct centity_s {
    /// from cg.frame
    pub currentState: entityState_t,
    /// from cg.nextFrame, if available
    pub nextState: entityState_t,
    /// true if next is valid to interpolate to
    pub interpolate: qboolean,
    /// true if cg.frame holds this entity
    pub currentValid: qboolean,
    /// move to playerEntity?
    pub muzzleFlashTime: c_int,
    pub previousEvent: c_int,
    pub teleportFlag: c_int,
    /// so missile trails can handle dropped initial packets
    pub trailTime: c_int,
    pub dustTrailTime: c_int,
    pub miscTime: c_int,
    /// last time this entity was found in a snapshot
    pub snapShotTime: c_int,
    pub pe: playerEntity_t,
    /// decay the error from this time
    pub errorTime: c_int,
    pub errorOrigin: vec3_t,
    pub errorAngles: vec3_t,
    /// false if origin / angles is an interpolation
    pub extrapolated: qboolean,
    pub rawOrigin: vec3_t,
    pub rawAngles: vec3_t,
    pub beamEnd: vec3_t,
    /// exact interpolated position of entity on this frame
    pub lerpOrigin: vec3_t,
    pub lerpAngles: vec3_t,
}
}
/// centity_t have a direct corespondence with gentity_t in the game, but
/// only the entityState_t is directly communicated to the cgame
pub type centity_t = centity_s;
q3zero::zeroable! {
/// local entities are created as a result of events or predicted actions,
/// and live independantly from all server transmitted entities
#[repr(C)]
#[derive(Copy, Clone)]
pub struct markPoly_s {
    pub time: c_int,
    pub markShader: qhandle_t,
    /// fade alpha instead of rgb
    pub alphaFade: qboolean,
    pub color: [f32; 4usize],
    pub poly: poly_t,
    pub verts: [polyVert_t; 10usize],
}
}
/// local entities are created as a result of events or predicted actions,
/// and live independantly from all server transmitted entities
pub type markPoly_t = markPoly_s;
pub const LE_MARK: leType_t = 0;
pub const LE_EXPLOSION: leType_t = 1;
pub const LE_SPRITE_EXPLOSION: leType_t = 2;
pub const LE_FRAGMENT: leType_t = 3;
pub const LE_MOVE_SCALE_FADE: leType_t = 4;
pub const LE_FALL_SCALE_FADE: leType_t = 5;
pub const LE_FADE_RGB: leType_t = 6;
pub const LE_SCALE_FADE: leType_t = 7;
pub const LE_SCOREPLUM: leType_t = 8;
#[cfg(missionpack)]
pub const LE_KAMIKAZE: leType_t = 9;
#[cfg(missionpack)]
pub const LE_INVULIMPACT: leType_t = 10;
#[cfg(missionpack)]
pub const LE_INVULJUICED: leType_t = 11;
#[cfg(missionpack)]
pub const LE_SHOWREFENTITY: leType_t = 12;
pub type leType_t = c_int;
/// do not scale size over time
pub const LEF_PUFF_DONT_SCALE: leFlag_t = 1;
/// tumble over time, used for ejecting shells
pub const LEF_TUMBLE: leFlag_t = 2;
/// sound 1 for kamikaze
pub const LEF_SOUND1: leFlag_t = 4;
/// sound 2 for kamikaze
pub const LEF_SOUND2: leFlag_t = 8;
pub type leFlag_t = c_int;
pub const LEMT_NONE: leMarkType_t = 0;
pub const LEMT_BURN: leMarkType_t = 1;
pub const LEMT_BLOOD: leMarkType_t = 2;
pub type leMarkType_t = c_int;
pub const LEBS_NONE: leBounceSoundType_t = 0;
pub const LEBS_BLOOD: leBounceSoundType_t = 1;
pub const LEBS_BRASS: leBounceSoundType_t = 2;
pub type leBounceSoundType_t = c_int;
q3zero::zeroable! {
#[repr(C)]
#[derive(Copy, Clone)]
pub struct localEntity_s {
    pub leType: leType_t,
    pub leFlags: c_int,
    pub startTime: c_int,
    pub endTime: c_int,
    pub fadeInTime: c_int,
    /// 1.0 / (endTime - startTime)
    pub lifeRate: f32,
    pub pos: trajectory_t,
    pub angles: trajectory_t,
    /// 0.0 = no bounce, 1.0 = perfect
    pub bounceFactor: f32,
    pub color: [f32; 4usize],
    pub radius: f32,
    pub light: f32,
    pub lightColor: vec3_t,
    /// mark to leave on fragment impact
    pub leMarkType: leMarkType_t,
    pub leBounceSoundType: leBounceSoundType_t,
    pub refEntity: refEntity_t,
}
}
pub type localEntity_t = localEntity_s;
q3zero::zeroable! {
///======================================================================
#[repr(C)]
#[derive(Copy, Clone)]
pub struct score_t {
    pub client: c_int,
    pub score: c_int,
    pub ping: c_int,
    pub time: c_int,
    pub scoreFlags: c_int,
    pub powerUps: c_int,
    pub accuracy: c_int,
    pub impressiveCount: c_int,
    pub excellentCount: c_int,
    pub guantletCount: c_int,
    pub defendCount: c_int,
    pub assistCount: c_int,
    pub captures: c_int,
    pub perfect: qboolean,
    pub team: c_int,
}
}
q3zero::zeroable! {
#[repr(C)]
#[derive(Copy, Clone)]
pub struct clientInfo_t {
    pub infoValid: qboolean,
    pub name: [c_char; 64usize],
    pub team: team_t,
    /// 0 = not bot, 1-5 = bot
    pub botSkill: c_int,
    pub color1: vec3_t,
    pub color2: vec3_t,
    /// updated by score servercmds
    pub score: c_int,
    /// location index for team mode
    pub location: c_int,
    /// you only get this info about your teammates
    pub health: c_int,
    pub armor: c_int,
    pub curWeapon: c_int,
    pub handicap: c_int,
    /// in tourney mode
    pub wins: c_int,
    /// in tourney mode
    pub losses: c_int,
    /// task in teamplay (offence/defence)
    pub teamTask: c_int,
    /// true when this is a team leader
    pub teamLeader: qboolean,
    /// so can display quad/flag status
    pub powerups: c_int,
    pub medkitUsageTime: c_int,
    pub invulnerabilityStartTime: c_int,
    pub invulnerabilityStopTime: c_int,
    pub breathPuffTime: c_int,
    /// when clientinfo is changed, the loading of models/skins/sounds
    /// can be deferred until you are dead, to prevent hitches in
    /// gameplay
    pub modelName: [c_char; 64usize],
    pub skinName: [c_char; 64usize],
    pub headModelName: [c_char; 64usize],
    pub headSkinName: [c_char; 64usize],
    pub redTeam: [c_char; 32usize],
    pub blueTeam: [c_char; 32usize],
    pub deferred: qboolean,
    /// true if using the new mission pack animations
    pub newAnims: qboolean,
    /// true if legs yaw is always the same as torso yaw
    pub fixedlegs: qboolean,
    /// true if torso never changes yaw
    pub fixedtorso: qboolean,
    /// move head in icon views
    pub headOffset: vec3_t,
    pub footsteps: footstep_t,
    /// from model
    pub gender: gender_t,
    pub legsModel: qhandle_t,
    pub legsSkin: qhandle_t,
    pub torsoModel: qhandle_t,
    pub torsoSkin: qhandle_t,
    pub headModel: qhandle_t,
    pub headSkin: qhandle_t,
    pub modelIcon: qhandle_t,
    pub animations: [animation_t; 37usize],
    pub sounds: [sfxHandle_t; 32usize],
}
}
q3zero::zeroable! {
/// each WP_* weapon enum has an associated weaponInfo_t
/// that contains media references necessary to present the
/// weapon and its effects
#[repr(C)]
#[derive(Copy, Clone)]
pub struct weaponInfo_s {
    pub registered: qboolean,
    /// in bg_itemlist
    pub item: Idx,
    /// the hands don't actually draw, they just position the weapon
    pub handsModel: qhandle_t,
    pub weaponModel: qhandle_t,
    pub barrelModel: qhandle_t,
    pub flashModel: qhandle_t,
    /// so it will rotate centered instead of by tag
    pub weaponMidpoint: vec3_t,
    pub flashDlight: f32,
    pub flashDlightColor: vec3_t,
    /// fast firing weapons randomly choose
    pub flashSound: [sfxHandle_t; 4usize],
    pub weaponIcon: qhandle_t,
    pub ammoIcon: qhandle_t,
    pub ammoModel: qhandle_t,
    pub missileModel: qhandle_t,
    pub missileSound: sfxHandle_t,
    pub missileTrailFunc: Option<fn(cx: Cx, ent: EntRef, wi: usize)>,
    pub missileDlight: f32,
    pub missileDlightColor: vec3_t,
    pub missileRenderfx: c_int,
    pub ejectBrassFunc: Option<fn(cx: Cx, ent: EntRef)>,
    pub trailRadius: f32,
    pub wiTrailTime: f32,
    pub readySound: sfxHandle_t,
    pub firingSound: sfxHandle_t,
    pub loopFireSound: qboolean,
}
}
/// each WP_* weapon enum has an associated weaponInfo_t
/// that contains media references necessary to present the
/// weapon and its effects
pub type weaponInfo_t = weaponInfo_s;
q3zero::zeroable! {
/// each IT_* item has an associated itemInfo_t
/// that constains media references necessary to present the
/// item and its effects
#[repr(C)]
#[derive(Copy, Clone)]
pub struct itemInfo_t {
    pub registered: qboolean,
    pub models: [qhandle_t; 4usize],
    pub icon: qhandle_t,
}
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct powerupInfo_t {
    pub itemNum: c_int,
}
q3zero::zeroable! {
#[repr(C)]
#[derive(Copy, Clone)]
pub struct skulltrail_t {
    pub positions: [vec3_t; 10usize],
    pub numpositions: c_int,
}
}
q3zero::zeroable! {
#[repr(C)]
#[derive(Copy, Clone)]
pub struct cg_t {
    /// incremented each frame
    pub clientFrame: c_int,
    pub clientNum: c_int,
    pub demoPlayback: qboolean,
    /// taking a level menu screenshot
    pub levelShot: qboolean,
    pub deferredPlayerLoading: c_int,
    /// don't defer players at initial startup
    pub loading: qboolean,
    /// don't play voice rewards, because game will end shortly
    pub intermissionStarted: qboolean,
    /// the number of snapshots the client system has received
    pub latestSnapshotNum: c_int,
    /// the time from latestSnapshotNum, so we don't need to read the snapshot yet
    pub latestSnapshotTime: c_int,
    /// the slot of activeSnapshots: cg.snap->serverTime <= cg.time
    pub snap: Idx,
    /// the slot of activeSnapshots: cg.nextSnap->serverTime > cg.time, or none
    pub nextSnap: Idx,
    pub activeSnapshots: [snapshot_t; 2usize],
    /// (float)( cg.time - cg.frame->serverTime ) / (cg.nextFrame->serverTime - cg.frame->serverTime)
    pub frameInterpolation: f32,
    pub thisFrameTeleport: qboolean,
    pub nextFrameTeleport: qboolean,
    /// cg.time - cg.oldTime
    pub frametime: c_int,
    /// this is the time value that the client
    pub time: c_int,
    /// time at last frame, used for missile trails and prediction checking
    pub oldTime: c_int,
    /// either cg.snap->time or cg.nextSnap->time
    pub physicsTime: c_int,
    /// 5 min, 1 min, overtime
    pub timelimitWarnings: c_int,
    pub fraglimitWarnings: c_int,
    /// set on a map restart to set back the weapon
    pub mapRestart: qboolean,
    /// during deaths, chasecams, etc
    pub renderingThirdPerson: qboolean,
    /// true if prediction has hit a trigger_teleport
    pub hyperspace: qboolean,
    pub predictedPlayerState: playerState_t,
    pub predictedPlayerEntity: centity_t,
    /// clear until the first call to CG_PredictPlayerState
    pub validPPS: qboolean,
    pub predictedErrorTime: c_int,
    pub predictedError: vec3_t,
    pub eventSequence: c_int,
    pub predictableEvents: [c_int; 16usize],
    /// for stair up smoothing
    pub stepChange: f32,
    pub stepTime: c_int,
    /// for duck viewheight smoothing
    pub duckChange: f32,
    pub duckTime: c_int,
    /// for landing hard
    pub landChange: f32,
    pub landTime: c_int,
    /// input state sent to server
    pub weaponSelect: c_int,
    /// auto rotating items
    pub autoAngles: vec3_t,
    pub autoAxis: [vec3_t; 3usize],
    pub autoAnglesFast: vec3_t,
    pub autoAxisFast: [vec3_t; 3usize],
    /// view rendering
    pub refdef: refdef_t,
    /// will be converted to refdef.viewaxis
    pub refdefViewAngles: vec3_t,
    /// zoom key
    pub zoomed: qboolean,
    pub zoomTime: c_int,
    pub zoomSensitivity: f32,
    /// information screen text during loading
    pub infoScreenText: [c_char; 1024usize],
    /// scoreboard
    pub scoresRequestTime: c_int,
    pub numScores: c_int,
    pub selectedScore: c_int,
    pub teamScores: [c_int; 2usize],
    pub scores: [score_t; 64usize],
    pub showScores: qboolean,
    pub scoreBoardShowing: qboolean,
    pub scoreFadeTime: c_int,
    pub killerName: [c_char; 32usize],
    /// list of names
    pub spectatorList: [c_char; 1024usize],
    /// length of list
    pub spectatorLen: c_int,
    /// width in device units
    pub spectatorWidth: f32,
    /// next time to offset
    pub spectatorTime: c_int,
    /// current paint x
    pub spectatorPaintX: c_int,
    /// current paint x
    pub spectatorPaintX2: c_int,
    /// current offset from start
    pub spectatorOffset: c_int,
    /// current offset from start
    pub spectatorPaintLen: c_int,
    /// skull trails
    pub skulltrails: [skulltrail_t; 64usize],
    /// centerprinting
    pub centerPrintTime: c_int,
    pub centerPrintCharWidth: c_int,
    pub centerPrintY: c_int,
    pub centerPrint: [c_char; 1024usize],
    pub centerPrintLines: c_int,
    /// 1 = low, 2 = empty
    pub lowAmmoWarning: c_int,
    /// kill timers for carnage reward
    pub lastKillTime: c_int,
    /// crosshair client ID
    pub crosshairClientNum: c_int,
    pub crosshairClientTime: c_int,
    /// powerup active flashing
    pub powerupActive: c_int,
    pub powerupTime: c_int,
    /// attacking player
    pub attackerTime: c_int,
    pub voiceTime: c_int,
    /// reward medals
    pub rewardStack: c_int,
    pub rewardTime: c_int,
    pub rewardCount: [c_int; 10usize],
    pub rewardShader: [qhandle_t; 10usize],
    pub rewardSound: [qhandle_t; 10usize],
    /// sound buffer mainly for announcer sounds
    pub soundBufferIn: c_int,
    pub soundBufferOut: c_int,
    pub soundTime: c_int,
    pub soundBuffer: [qhandle_t; 20usize],
    /// for voice chat buffer
    pub voiceChatTime: c_int,
    pub voiceChatBufferIn: c_int,
    pub voiceChatBufferOut: c_int,
    /// warmup countdown
    pub warmup: c_int,
    pub warmupCount: c_int,
    ///==========================
    pub itemPickup: c_int,
    pub itemPickupTime: c_int,
    /// the pulse around the crosshair is timed seperately
    pub itemPickupBlendTime: c_int,
    pub weaponSelectTime: c_int,
    pub weaponAnimation: c_int,
    pub weaponAnimationTime: c_int,
    /// blend blobs
    pub damageTime: f32,
    pub damageX: f32,
    pub damageY: f32,
    pub damageValue: f32,
    /// status bar head
    pub headYaw: f32,
    pub headEndPitch: f32,
    pub headEndYaw: f32,
    pub headEndTime: c_int,
    pub headStartPitch: f32,
    pub headStartYaw: f32,
    pub headStartTime: c_int,
    /// view movement
    pub v_dmg_time: f32,
    pub v_dmg_pitch: f32,
    pub v_dmg_roll: f32,
    /// weapon kicks
    pub kick_angles: vec3_t,
    pub kick_origin: vec3_t,
    /// temp working variables for player view
    pub bobfracsin: f32,
    pub bobcycle: c_int,
    pub xyspeed: f32,
    pub nextOrbitTime: c_int,
    /// development tool
    pub testModelEntity: refEntity_t,
    pub testModelName: [c_char; 64usize],
    pub testGun: qboolean,
}
}

impl cg_t {
    /// cg.snap (which the C dereferenced unchecked once a 3D view was up).
    #[inline]
    pub fn snap(&self) -> &snapshot_t {
        &self.activeSnapshots[self.snap.get().expect("cg.snap is NULL")]
    }

    #[inline]
    pub fn snap_mut(&mut self) -> &mut snapshot_t {
        &mut self.activeSnapshots[self.snap.get().expect("cg.snap is NULL")]
    }

    #[inline]
    pub fn next_snap(&self) -> &snapshot_t {
        &self.activeSnapshots[self.nextSnap.get().expect("cg.nextSnap is NULL")]
    }
}
q3zero::zeroable! {
/// all of the model, shader, and sound references that are
/// loaded at gamestate time are stored in cgMedia_t
/// Other media that can be tied to clients, weapons, or items are
/// stored in the clientInfo_t, itemInfo_t, weaponInfo_t, and powerupInfo_t
#[repr(C)]
#[derive(Copy, Clone)]
pub struct cgMedia_t {
    pub charsetShader: qhandle_t,
    pub charsetProp: qhandle_t,
    pub charsetPropGlow: qhandle_t,
    pub charsetPropB: qhandle_t,
    pub whiteShader: qhandle_t,
    pub redCubeModel: qhandle_t,
    pub blueCubeModel: qhandle_t,
    pub redCubeIcon: qhandle_t,
    pub blueCubeIcon: qhandle_t,
    pub redFlagModel: qhandle_t,
    pub blueFlagModel: qhandle_t,
    pub neutralFlagModel: qhandle_t,
    pub redFlagShader: [qhandle_t; 3usize],
    pub blueFlagShader: [qhandle_t; 3usize],
    pub flagShader: [qhandle_t; 4usize],
    pub flagPoleModel: qhandle_t,
    pub flagFlapModel: qhandle_t,
    pub redFlagFlapSkin: qhandle_t,
    pub blueFlagFlapSkin: qhandle_t,
    pub neutralFlagFlapSkin: qhandle_t,
    pub redFlagBaseModel: qhandle_t,
    pub blueFlagBaseModel: qhandle_t,
    pub neutralFlagBaseModel: qhandle_t,
    #[cfg(missionpack)]
    pub overloadBaseModel: qhandle_t,
    #[cfg(missionpack)]
    pub overloadTargetModel: qhandle_t,
    #[cfg(missionpack)]
    pub overloadLightsModel: qhandle_t,
    #[cfg(missionpack)]
    pub overloadEnergyModel: qhandle_t,
    #[cfg(missionpack)]
    pub harvesterModel: qhandle_t,
    #[cfg(missionpack)]
    pub harvesterRedSkin: qhandle_t,
    #[cfg(missionpack)]
    pub harvesterBlueSkin: qhandle_t,
    #[cfg(missionpack)]
    pub harvesterNeutralModel: qhandle_t,
    pub armorModel: qhandle_t,
    pub armorIcon: qhandle_t,
    pub teamStatusBar: qhandle_t,
    pub deferShader: qhandle_t,
    /// gib explosions
    pub gibAbdomen: qhandle_t,
    pub gibArm: qhandle_t,
    pub gibChest: qhandle_t,
    pub gibFist: qhandle_t,
    pub gibFoot: qhandle_t,
    pub gibForearm: qhandle_t,
    pub gibIntestine: qhandle_t,
    pub gibLeg: qhandle_t,
    pub gibSkull: qhandle_t,
    pub gibBrain: qhandle_t,
    pub smoke2: qhandle_t,
    pub machinegunBrassModel: qhandle_t,
    pub shotgunBrassModel: qhandle_t,
    pub railRingsShader: qhandle_t,
    pub railCoreShader: qhandle_t,
    pub lightningShader: qhandle_t,
    pub friendShader: qhandle_t,
    pub balloonShader: qhandle_t,
    pub connectionShader: qhandle_t,
    pub selectShader: qhandle_t,
    pub viewBloodShader: qhandle_t,
    pub tracerShader: qhandle_t,
    pub crosshairShader: [qhandle_t; 10usize],
    pub lagometerShader: qhandle_t,
    pub backTileShader: qhandle_t,
    pub noammoShader: qhandle_t,
    pub smokePuffShader: qhandle_t,
    pub shotgunSmokePuffShader: qhandle_t,
    pub plasmaBallShader: qhandle_t,
    pub waterBubbleShader: qhandle_t,
    pub bloodTrailShader: qhandle_t,
    #[cfg(missionpack)]
    pub nailPuffShader: qhandle_t,
    #[cfg(missionpack)]
    pub blueProxMine: qhandle_t,
    pub numberShaders: [qhandle_t; 11usize],
    pub shadowMarkShader: qhandle_t,
    pub botSkillShaders: [qhandle_t; 5usize],
    /// wall mark shaders
    pub wakeMarkShader: qhandle_t,
    pub bloodMarkShader: qhandle_t,
    pub bulletMarkShader: qhandle_t,
    pub burnMarkShader: qhandle_t,
    pub holeMarkShader: qhandle_t,
    pub energyMarkShader: qhandle_t,
    /// powerup shaders
    pub quadShader: qhandle_t,
    pub redQuadShader: qhandle_t,
    pub quadWeaponShader: qhandle_t,
    pub invisShader: qhandle_t,
    pub regenShader: qhandle_t,
    pub battleSuitShader: qhandle_t,
    pub battleWeaponShader: qhandle_t,
    pub hastePuffShader: qhandle_t,
    pub redKamikazeShader: qhandle_t,
    pub blueKamikazeShader: qhandle_t,
    /// weapon effect models
    pub bulletFlashModel: qhandle_t,
    pub ringFlashModel: qhandle_t,
    pub dishFlashModel: qhandle_t,
    pub lightningExplosionModel: qhandle_t,
    /// weapon effect shaders
    pub railExplosionShader: qhandle_t,
    pub plasmaExplosionShader: qhandle_t,
    pub bulletExplosionShader: qhandle_t,
    pub rocketExplosionShader: qhandle_t,
    pub grenadeExplosionShader: qhandle_t,
    pub bfgExplosionShader: qhandle_t,
    pub bloodExplosionShader: qhandle_t,
    /// special effects models
    pub teleportEffectModel: qhandle_t,
    pub teleportEffectShader: qhandle_t,
    #[cfg(missionpack)]
    pub kamikazeEffectModel: qhandle_t,
    #[cfg(missionpack)]
    pub kamikazeShockWave: qhandle_t,
    #[cfg(missionpack)]
    pub kamikazeHeadModel: qhandle_t,
    #[cfg(missionpack)]
    pub kamikazeHeadTrail: qhandle_t,
    #[cfg(missionpack)]
    pub guardPowerupModel: qhandle_t,
    #[cfg(missionpack)]
    pub scoutPowerupModel: qhandle_t,
    #[cfg(missionpack)]
    pub doublerPowerupModel: qhandle_t,
    #[cfg(missionpack)]
    pub ammoRegenPowerupModel: qhandle_t,
    #[cfg(missionpack)]
    pub invulnerabilityImpactModel: qhandle_t,
    #[cfg(missionpack)]
    pub invulnerabilityJuicedModel: qhandle_t,
    #[cfg(missionpack)]
    pub medkitUsageModel: qhandle_t,
    #[cfg(missionpack)]
    pub dustPuffShader: qhandle_t,
    #[cfg(missionpack)]
    pub heartShader: qhandle_t,
    pub invulnerabilityPowerupModel: qhandle_t,
    /// scoreboard headers
    pub scoreboardName: qhandle_t,
    pub scoreboardPing: qhandle_t,
    pub scoreboardScore: qhandle_t,
    pub scoreboardTime: qhandle_t,
    /// medals shown during gameplay
    pub medalImpressive: qhandle_t,
    pub medalExcellent: qhandle_t,
    pub medalGauntlet: qhandle_t,
    pub medalDefend: qhandle_t,
    pub medalAssist: qhandle_t,
    pub medalCapture: qhandle_t,
    /// sounds
    pub quadSound: sfxHandle_t,
    pub tracerSound: sfxHandle_t,
    pub selectSound: sfxHandle_t,
    pub useNothingSound: sfxHandle_t,
    pub wearOffSound: sfxHandle_t,
    pub footsteps: [[sfxHandle_t; 4usize]; 7usize],
    pub sfx_lghit1: sfxHandle_t,
    pub sfx_lghit2: sfxHandle_t,
    pub sfx_lghit3: sfxHandle_t,
    pub sfx_ric1: sfxHandle_t,
    pub sfx_ric2: sfxHandle_t,
    pub sfx_ric3: sfxHandle_t,
    pub sfx_railg: sfxHandle_t,
    pub sfx_rockexp: sfxHandle_t,
    pub sfx_plasmaexp: sfxHandle_t,
    #[cfg(missionpack)]
    pub sfx_proxexp: sfxHandle_t,
    #[cfg(missionpack)]
    pub sfx_nghit: sfxHandle_t,
    #[cfg(missionpack)]
    pub sfx_nghitflesh: sfxHandle_t,
    #[cfg(missionpack)]
    pub sfx_nghitmetal: sfxHandle_t,
    #[cfg(missionpack)]
    pub sfx_chghit: sfxHandle_t,
    #[cfg(missionpack)]
    pub sfx_chghitflesh: sfxHandle_t,
    #[cfg(missionpack)]
    pub sfx_chghitmetal: sfxHandle_t,
    #[cfg(missionpack)]
    pub kamikazeExplodeSound: sfxHandle_t,
    #[cfg(missionpack)]
    pub kamikazeImplodeSound: sfxHandle_t,
    #[cfg(missionpack)]
    pub kamikazeFarSound: sfxHandle_t,
    #[cfg(missionpack)]
    pub useInvulnerabilitySound: sfxHandle_t,
    #[cfg(missionpack)]
    pub invulnerabilityImpactSound1: sfxHandle_t,
    #[cfg(missionpack)]
    pub invulnerabilityImpactSound2: sfxHandle_t,
    #[cfg(missionpack)]
    pub invulnerabilityImpactSound3: sfxHandle_t,
    #[cfg(missionpack)]
    pub invulnerabilityJuicedSound: sfxHandle_t,
    #[cfg(missionpack)]
    pub obeliskHitSound1: sfxHandle_t,
    #[cfg(missionpack)]
    pub obeliskHitSound2: sfxHandle_t,
    #[cfg(missionpack)]
    pub obeliskHitSound3: sfxHandle_t,
    #[cfg(missionpack)]
    pub obeliskRespawnSound: sfxHandle_t,
    #[cfg(missionpack)]
    pub winnerSound: sfxHandle_t,
    #[cfg(missionpack)]
    pub loserSound: sfxHandle_t,
    #[cfg(missionpack)]
    pub youSuckSound: sfxHandle_t,
    pub gibSound: sfxHandle_t,
    pub gibBounce1Sound: sfxHandle_t,
    pub gibBounce2Sound: sfxHandle_t,
    pub gibBounce3Sound: sfxHandle_t,
    pub teleInSound: sfxHandle_t,
    pub teleOutSound: sfxHandle_t,
    pub noAmmoSound: sfxHandle_t,
    pub respawnSound: sfxHandle_t,
    pub talkSound: sfxHandle_t,
    pub landSound: sfxHandle_t,
    pub fallSound: sfxHandle_t,
    pub jumpPadSound: sfxHandle_t,
    pub oneMinuteSound: sfxHandle_t,
    pub fiveMinuteSound: sfxHandle_t,
    pub suddenDeathSound: sfxHandle_t,
    pub threeFragSound: sfxHandle_t,
    pub twoFragSound: sfxHandle_t,
    pub oneFragSound: sfxHandle_t,
    pub hitSound: sfxHandle_t,
    pub hitSoundHighArmor: sfxHandle_t,
    pub hitSoundLowArmor: sfxHandle_t,
    pub hitTeamSound: sfxHandle_t,
    pub impressiveSound: sfxHandle_t,
    pub excellentSound: sfxHandle_t,
    pub deniedSound: sfxHandle_t,
    pub humiliationSound: sfxHandle_t,
    pub assistSound: sfxHandle_t,
    pub defendSound: sfxHandle_t,
    pub firstImpressiveSound: sfxHandle_t,
    pub firstExcellentSound: sfxHandle_t,
    pub firstHumiliationSound: sfxHandle_t,
    pub takenLeadSound: sfxHandle_t,
    pub tiedLeadSound: sfxHandle_t,
    pub lostLeadSound: sfxHandle_t,
    pub voteNow: sfxHandle_t,
    pub votePassed: sfxHandle_t,
    pub voteFailed: sfxHandle_t,
    pub watrInSound: sfxHandle_t,
    pub watrOutSound: sfxHandle_t,
    pub watrUnSound: sfxHandle_t,
    pub flightSound: sfxHandle_t,
    pub medkitSound: sfxHandle_t,
    pub weaponHoverSound: sfxHandle_t,
    /// teamplay sounds
    pub captureAwardSound: sfxHandle_t,
    pub redScoredSound: sfxHandle_t,
    pub blueScoredSound: sfxHandle_t,
    pub redLeadsSound: sfxHandle_t,
    pub blueLeadsSound: sfxHandle_t,
    pub teamsTiedSound: sfxHandle_t,
    pub captureYourTeamSound: sfxHandle_t,
    pub captureOpponentSound: sfxHandle_t,
    pub returnYourTeamSound: sfxHandle_t,
    pub returnOpponentSound: sfxHandle_t,
    pub takenYourTeamSound: sfxHandle_t,
    pub takenOpponentSound: sfxHandle_t,
    pub redFlagReturnedSound: sfxHandle_t,
    pub blueFlagReturnedSound: sfxHandle_t,
    pub neutralFlagReturnedSound: sfxHandle_t,
    pub enemyTookYourFlagSound: sfxHandle_t,
    pub enemyTookTheFlagSound: sfxHandle_t,
    pub yourTeamTookEnemyFlagSound: sfxHandle_t,
    pub yourTeamTookTheFlagSound: sfxHandle_t,
    pub youHaveFlagSound: sfxHandle_t,
    pub yourBaseIsUnderAttackSound: sfxHandle_t,
    pub holyShitSound: sfxHandle_t,
    /// tournament sounds
    pub count3Sound: sfxHandle_t,
    pub count2Sound: sfxHandle_t,
    pub count1Sound: sfxHandle_t,
    pub countFightSound: sfxHandle_t,
    pub countPrepareSound: sfxHandle_t,
    /// new stuff
    #[cfg(missionpack)]
    pub patrolShader: qhandle_t,
    #[cfg(missionpack)]
    pub assaultShader: qhandle_t,
    #[cfg(missionpack)]
    pub campShader: qhandle_t,
    #[cfg(missionpack)]
    pub followShader: qhandle_t,
    #[cfg(missionpack)]
    pub defendShader: qhandle_t,
    #[cfg(missionpack)]
    pub teamLeaderShader: qhandle_t,
    #[cfg(missionpack)]
    pub retrieveShader: qhandle_t,
    #[cfg(missionpack)]
    pub escortShader: qhandle_t,
    #[cfg(missionpack)]
    pub flagShaders: [qhandle_t; 3usize],
    #[cfg(missionpack)]
    pub countPrepareTeamSound: sfxHandle_t,
    #[cfg(missionpack)]
    pub ammoregenSound: sfxHandle_t,
    #[cfg(missionpack)]
    pub doublerSound: sfxHandle_t,
    #[cfg(missionpack)]
    pub guardSound: sfxHandle_t,
    #[cfg(missionpack)]
    pub scoutSound: sfxHandle_t,
    pub cursor: qhandle_t,
    pub selectCursor: qhandle_t,
    pub sizeCursor: qhandle_t,
    pub regenSound: sfxHandle_t,
    pub protectSound: sfxHandle_t,
    pub n_healthSound: sfxHandle_t,
    pub hgrenb1aSound: sfxHandle_t,
    pub hgrenb2aSound: sfxHandle_t,
    pub wstbimplSound: sfxHandle_t,
    pub wstbimpmSound: sfxHandle_t,
    pub wstbimpdSound: sfxHandle_t,
    pub wstbactvSound: sfxHandle_t,
}
}
q3zero::zeroable! {
/// The client game static (cgs) structure hold everything
/// loaded or calculated from the gamestate.  It will NOT
/// be cleared when a tournement restart is done, allowing
/// all clients to begin playing instantly
#[repr(C)]
#[derive(Copy, Clone)]
pub struct cgs_t {
    /// gamestate from server
    pub gameState: gameState_t,
    /// rendering configuration
    pub glconfig: glconfig_t,
    /// derived from glconfig
    pub screenXScale: f32,
    pub screenYScale: f32,
    pub screenXBias: f32,
    /// reliable command stream counter
    pub serverCommandSequence: c_int,
    /// the number of snapshots cgame has requested
    pub processedSnapshotNum: c_int,
    /// detected on startup by checking sv_running
    pub localServer: qboolean,
    /// parsed from serverinfo
    pub gametype: gametype_t,
    pub dmflags: c_int,
    pub teamflags: c_int,
    pub fraglimit: c_int,
    pub capturelimit: c_int,
    pub timelimit: c_int,
    pub maxclients: c_int,
    pub mapname: [c_char; 64usize],
    pub redTeam: [c_char; 64usize],
    pub blueTeam: [c_char; 64usize],
    pub voteTime: c_int,
    pub voteYes: c_int,
    pub voteNo: c_int,
    /// beep whenever changed
    pub voteModified: qboolean,
    pub voteString: [c_char; 1024usize],
    pub teamVoteTime: [c_int; 2usize],
    pub teamVoteYes: [c_int; 2usize],
    pub teamVoteNo: [c_int; 2usize],
    /// beep whenever changed
    pub teamVoteModified: [qboolean; 2usize],
    pub teamVoteString: [[c_char; 1024usize]; 2usize],
    pub levelStartTime: c_int,
    /// from configstrings
    pub scores1: c_int,
    /// from configstrings
    pub scores2: c_int,
    /// flag status from configstrings
    pub redflag: c_int,
    /// flag status from configstrings
    pub blueflag: c_int,
    pub flagStatus: c_int,
    pub newHud: qboolean,
    ///
    /// locally derived information from gamestate
    ///
    pub gameModels: [qhandle_t; 256usize],
    pub gameSounds: [sfxHandle_t; 256usize],
    pub numInlineModels: c_int,
    pub inlineDrawModel: [qhandle_t; 256usize],
    pub inlineModelMidpoints: [vec3_t; 256usize],
    pub clientinfo: [clientInfo_t; 64usize],
    /// teamchat width is *3 because of embedded color codes
    pub teamChatMsgs: [[c_char; 241usize]; 8usize],
    pub teamChatMsgTimes: [c_int; 8usize],
    pub teamChatPos: c_int,
    pub teamLastChatPos: c_int,
    pub cursorX: c_int,
    pub cursorY: c_int,
    pub eventHandling: qboolean,
    pub mouseCaptured: qboolean,
    pub sizingHud: qboolean,
    /// the menu Display_CaptureItem found (a number in ui_shared's Menus)
    pub capturedItem: Idx,
    pub activeCursor: qhandle_t,
    /// orders
    pub currentOrder: c_int,
    pub orderPending: qboolean,
    pub orderTime: c_int,
    pub currentVoiceClient: c_int,
    pub acceptOrderTime: c_int,
    pub acceptTask: c_int,
    pub acceptLeader: c_int,
    pub acceptVoice: [c_char; 32usize],
    /// media
    pub media: cgMedia_t,
}
}
pub const SYSTEM_PRINT: q3print_t = 0;
pub const CHAT_PRINT: q3print_t = 1;
pub const TEAMCHAT_PRINT: q3print_t = 2;
pub type q3print_t = c_int;

// plain data, all-zero at CG_Init as the C's memset left it (Idx::NONE is zero)

