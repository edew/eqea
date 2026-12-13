//! The module's state: what were cg_main.c's `cg`, `cgs`, `cg_entities`,
//! cg_weapons, cg_items, the vmCvar_ts, and every other file's globals and
//! function statics, in one [`CgState`] in one [`Global`].
//!
//! An engine entry ([`enter`]) takes the state once, and every function
//! below it gets it as its first parameter, `cx: Cx` (a `&mut CgState`).
//! What the C kept pointers to (`cg.snap` into `cg.activeSnapshots`, `cent`
//! into `cg_entities`, `ci` into `cgs.clientinfo`, the local entity and
//! mark lists, the solid entity lists) is named by index.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3shared::global::Global;

q3zero::zeroable! {
/// The module's state.
#[derive(Clone)]
pub struct CgState {
    /// the vmCvar_ts (cg_main.c's cvarTable and the extern ones)
    pub cv: CgCvars,
    #[cfg(missionpack)]
    /// a number in ui_shared's Menus
    pub menuScoreboard: Idx,
    pub drawTeamOverlayModificationCount: c_int,
    pub sortedTeamPlayers: [c_int; TEAM_MAXOVERLAY as usize],
    pub numSortedTeamPlayers: c_int,
    #[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
    pub systemChat: [c_char; 256],
    #[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
    pub teamChat1: [c_char; 256],
    #[cfg_attr(not(missionpack), allow(dead_code))] // MISSIONPACK code uses it
    pub teamChat2: [c_char; 256],
    pub CG_DrawFPS_previousTimes: [c_int; FPS_FRAMES as usize],
    pub CG_DrawFPS_index: c_int,
    pub CG_DrawFPS_previous: c_int,
    pub lagometer: lagometer_t,
    #[cfg(missionpack)]
    pub firstTime: qboolean,
    #[cfg(missionpack)]
    pub proxTime: c_int,
    #[cfg(missionpack)]
    pub proxCounter: c_int,
    #[cfg(missionpack)]
    pub proxTick: c_int,
    pub CG_FadeColor_color: vec4_t,
    pub CG_SmokePuff_seed: c_int,
    pub CG_ScorePlum_lastPos: vec3_t,
    pub CG_PlaceString_str: [c_char; 64],
    pub loadingPlayerIconCount: c_int,
    pub loadingItemIconCount: c_int,
    pub loadingPlayerIcons: [qhandle_t; MAX_LOADING_PLAYER_ICONS],
    pub loadingItemIcons: [qhandle_t; MAX_LOADING_ITEM_ICONS],
    pub cg_localEntities: [localEntity_t; MAX_LOCAL_ENTITIES],
    /// which of cg_localEntities are active, newest first
    pub cg_localEntityList: ListPool<MAX_LOCAL_ENTITIES>,
    /// ui_shared's state, with the C's cgDC data in its `DC` (made at
    /// [`CgState::load`]: not all-zero, so it is not in the zeroed state)
    #[cfg(missionpack)]
    pub ui: Option<Box<UiShared>>,
    pub forceModelModificationCount: c_int,
    pub cg: cg_t,
    pub cgs: cgs_t,
    pub cg_entities: [centity_t; MAX_GENTITIES as usize],
    pub cg_weapons: [weaponInfo_t; MAX_WEAPONS as usize],
    pub cg_items: [itemInfo_t; MAX_ITEMS as usize],
    pub CG_Argv_buffer: [c_char; MAX_STRING_CHARS as usize],
    #[cfg(missionpack)]
    pub CG_LoadMenus_buf: [c_char; MAX_MENUDEFFILE as usize],
    /// which of cg_markPolys are active, newest first
    pub cg_markPolyList: ListPool<{ MAX_MARK_POLYS as usize }>,
    pub cg_markPolys: [markPoly_t; MAX_MARK_POLYS as usize],
    pub markTotal: c_int,
    pub shaderAnims: [[qhandle_t; MAX_SHADER_ANIM_FRAMES]; MAX_SHADER_ANIMS],
    pub numShaderAnims: c_int,
    /// which of particles are active, newest first
    pub particleList: ListPool<MAX_PARTICLES>,
    pub particles: [cparticle_t; MAX_PARTICLES],
    pub initparticles: qboolean,
    pub pvright: vec3_t,
    pub pvup: vec3_t,
    pub cg_pmove: pmove_t,
    pub cg_numSolidEntities: c_int,
    /// entity numbers
    pub cg_solidEntities: [c_int; MAX_ENTITIES_IN_SNAPSHOT as usize],
    pub cg_numTriggerEntities: c_int,
    /// entity numbers
    pub cg_triggerEntities: [c_int; MAX_ENTITIES_IN_SNAPSHOT as usize],
    /// true if local client has been displayed
    pub localClient: qboolean,
    #[cfg(missionpack)]
    pub voiceChatLists: [voiceChatList_t; MAX_VOICEFILES],
    #[cfg(missionpack)]
    pub headModelVoiceChat: [headModelVoiceChat_t; MAX_HEADMODELS],
    #[cfg(missionpack)]
    pub voiceChatBuffer: [bufferedVoiceChat_t; MAX_VOICECHATBUFFER as usize],
    /// set by [`CgState::load`]
    loaded: qboolean,
}
}

impl CgState {
    /// The fields whose C globals start non-zero, set at the module's first
    /// entry after a load: the state itself starts all zero, so it stays in
    /// .bss (several MB), and the module reset zeroes it as it did the C's.
    fn load(&mut self) {
        self.loaded = qtrue;
        self.drawTeamOverlayModificationCount = -1;
        #[cfg(missionpack)]
        {
            self.firstTime = qtrue;
        }
        #[cfg(missionpack)]
        {
            self.ui = Some(Box::new(UiShared::new()));
        }
        self.CG_SmokePuff_seed = 0x92;
        self.forceModelModificationCount = -1;
    }
}


// All-zero is the state at load (the C's .bss)
q3shared::global!(static CG: CgState = q3zero::zeroed(););

/// The module's state, as every function below the entry points gets it:
/// `cx: Cx` is a plain `&mut CgState`, passed down (reborrowed at each call).
/// Nothing keeps a pointer into the state: what the C pointed at, the code
/// names by index (`EntRef`, a `cgs.clientinfo` number, a local entity slot).
pub type Cx<'a> = &'a mut CgState;

/// What an engine entry holds: the state itself, or, when the engine calls
/// back into the module while an outer call holds it (the loading screen:
/// trap_UpdateScreen draws through CG_DrawActiveFrame), the state the outer
/// call parked for it ([`update_screen`]).
pub enum Entry {
    Owned(q3core::global::Entered<'static, CgState>),
    Parked(Option<Box<CgState>>),
}

impl std::ops::Deref for Entry {
    type Target = CgState;
    fn deref(&self) -> &CgState {
        match self {
            Entry::Owned(g) => g,
            Entry::Parked(b) => b.as_ref().unwrap(),
        }
    }
}
impl std::ops::DerefMut for Entry {
    fn deref_mut(&mut self) -> &mut CgState {
        match self {
            Entry::Owned(g) => g,
            Entry::Parked(b) => b.as_mut().unwrap(),
        }
    }
}
impl Drop for Entry {
    fn drop(&mut self) {
        if let Entry::Parked(b) = self {
            *PARKED.enter() = b.take();
        }
    }
}

// The state an outer call parked for a nested engine entry
q3shared::global!(static PARKED: Option<Box<CgState>> = None;);

/// The state at an entry point (an engine call into the module: CgameExports'
/// methods): exclusive for as long as the guard lives. A nested entry (see
/// [`Entry`]) gets the state parked by [`update_screen`]; any other second
/// entry panics.
#[track_caller]
pub fn enter() -> Entry {
    match CG.try_enter() {
        Some(mut g) => {
            if g.loaded == 0 {
                g.load();
            }
            Entry::Owned(g)
        }
        None => Entry::Parked(Some(
            PARKED.enter().take().expect("cgame entered twice: re-entrant use of the module's state"),
        )),
    }
}

/// `trap_UpdateScreen`, which makes the client draw a frame: through
/// CG_DrawActiveFrame, a nested entry that needs the state. The state is
/// moved out of `cx` for the call (into the slot that nested entry takes it
/// from) and moved back after, so `cx` is not used while another reference
/// to it is live.
pub fn update_screen(cx: Cx) {
    let mut parked: Box<CgState> = Box::new(q3zero::zeroed());
    std::mem::swap(cx, &mut *parked);
    *PARKED.enter() = Some(parked);
    struct Restore<'a>(&'a mut CgState);
    impl Drop for Restore<'_> {
        fn drop(&mut self) {
            if let Some(mut b) = PARKED.enter().take() {
                std::mem::swap(self.0, &mut *b);
            }
        }
    }
    let _restore = Restore(cx);
    trap_UpdateScreen();
}

/// A centity_t, by index: the C's `centity_t *` pointed either into
/// cg_entities or at cg.predictedPlayerEntity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntRef {
    /// cg_entities[n]
    Ent(usize),
    /// cg.predictedPlayerEntity
    Predicted,
}

impl CgState {
    /// the centity_t `e` names
    #[inline(always)]
    pub fn cent(&self, e: EntRef) -> &centity_t {
        match e {
            EntRef::Ent(n) => &self.cg_entities[n],
            EntRef::Predicted => &self.cg.predictedPlayerEntity,
        }
    }
    #[inline(always)]
    pub fn cent_mut(&mut self, e: EntRef) -> &mut centity_t {
        match e {
            EntRef::Ent(n) => &mut self.cg_entities[n],
            EntRef::Predicted => &mut self.cg.predictedPlayerEntity,
        }
    }
}

#[cfg(missionpack)]
impl CgState {
    /// ui_shared's state (the C's statics)
    #[inline(always)]
    pub fn ui(&mut self) -> &mut UiShared {
        self.ui.as_mut().expect("ui_shared's state is made at the module's load")
    }
    /// the C's cgDC data
    #[inline(always)]
    pub fn dc(&self) -> &displayContextDef_t {
        &self.ui.as_ref().expect("ui_shared's state is made at the module's load").DC
    }
    #[inline(always)]
    pub fn dc_mut(&mut self) -> &mut displayContextDef_t {
        &mut self.ui().DC
    }
}

/// Puts the module's globals back to their startup values, as id's dlclose
/// and the next dlopen did (VM_Create calls this before `set_imports`).
pub fn reset() {
    CG.reset();
    PARKED.reset();
}
