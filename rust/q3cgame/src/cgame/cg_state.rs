//! The module's state: what were cg_main.c's `cg`, `cgs`, `cg_entities`,
//! cg_weapons, cg_items, the vmCvar_ts, and every other file's globals and
//! function statics, in one [`CgState`] in one [`Global`] (phase 5).
//!
//! Functions reach it through a [`Cx`], their first parameter: vmMain takes
//! it once ([`Cx::entry`]) and passes it down. A `Cx` is a raw pointer, not
//! a `&mut CgState`, on purpose: the module keeps pointers into its own
//! state everywhere, as the C did (`cg.snap` into `cg.activeSnapshots`,
//! `cent` into `cg_entities`, `ci` into `cgs.clientinfo`, the local entity
//! and mark lists, the solid entity lists), and hands them down next to the
//! state. A `&mut CgState` parameter is `noalias` to LLVM, which would then
//! assume such a pointer never touches the state, and could reorder or
//! drop the accesses. Through a `Cx` every access is a plain place through
//! one pointer, as the `static mut`s were.
//!
//! Re-entrancy: ui_shared's display context (missionpack) and pmove's trace
//! call back into the module while a `Cx` is live further up; those
//! callbacks (the `*_cb` functions) take their own [`Cx::entry`], which is
//! harmless for the same reason.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3shared::global::Global;

/// The module's state.
pub struct CgState {
    /// the vmCvar_ts (cg_main.c's cvarTable and the extern ones)
    pub cv: CgCvars,
    #[cfg(missionpack)]
    pub menuScoreboard: *mut menuDef_t,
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
    /// double linked list
    pub cg_activeLocalEntities: localEntity_t,
    /// single linked list
    pub cg_freeLocalEntities: *mut localEntity_t,
    #[cfg(missionpack)]
    pub cgDC: displayContextDef_t,
    pub forceModelModificationCount: c_int,
    pub cg: cg_t,
    pub cgs: cgs_t,
    pub cg_entities: [centity_t; MAX_GENTITIES as usize],
    pub cg_weapons: [weaponInfo_t; MAX_WEAPONS as usize],
    pub cg_items: [itemInfo_t; MAX_ITEMS as usize],
    pub CG_Argv_buffer: [c_char; MAX_STRING_CHARS as usize],
    #[cfg(missionpack)]
    pub CG_LoadMenus_buf: [c_char; MAX_MENUDEFFILE as usize],
    /// double linked list
    pub cg_activeMarkPolys: markPoly_t,
    /// single linked list
    pub cg_freeMarkPolys: *mut markPoly_t,
    pub cg_markPolys: [markPoly_t; MAX_MARK_POLYS as usize],
    pub markTotal: c_int,
    pub shaderAnims: [[qhandle_t; MAX_SHADER_ANIM_FRAMES]; MAX_SHADER_ANIMS],
    pub numShaderAnims: c_int,
    pub active_particles: *mut cparticle_t,
    pub free_particles: *mut cparticle_t,
    pub particles: [cparticle_t; MAX_PARTICLES],
    pub cl_numparticles: c_int,
    pub initparticles: qboolean,
    pub pvright: vec3_t,
    pub pvup: vec3_t,
    pub cg_pmove: pmove_t,
    pub cg_numSolidEntities: c_int,
    pub cg_solidEntities: [*mut centity_t; MAX_ENTITIES_IN_SNAPSHOT as usize],
    pub cg_numTriggerEntities: c_int,
    pub cg_triggerEntities: [*mut centity_t; MAX_ENTITIES_IN_SNAPSHOT as usize],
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
        self.CG_SmokePuff_seed = 0x92;
        self.forceModelModificationCount = -1;
        self.cl_numparticles = MAX_PARTICLES as c_int;
    }
}

// SAFETY: every field is plain data (integers, floats, arrays, raw pointers,
// Option<fn>), valid all zero, as the C's .bss was
static CG: Global<CgState> = Global::new(unsafe { std::mem::zeroed() });

/// The module's state, as the functions below vmMain get it: a pointer to
/// [`CG`] (see the module doc for why not a `&mut`).
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Cx(*mut CgState);

impl Cx {
    /// The state, at an entry point: vmMain, or a callback the module's own
    /// calls lead to (ui_shared's display context, pmove's trace).
    ///
    /// # Safety
    /// Every `Cx` points at the one state, and `Deref`/`DerefMut` hand out
    /// references to it: callers (all the module's functions taking a `Cx`
    /// are `unsafe fn` for this) must not hold a reference from one across
    /// a use of another, nor across a call that takes a `Cx`.
    #[inline(always)]
    pub unsafe fn entry() -> Cx {
        let s = CG.get();
        if s.loaded == 0 {
            s.load();
        }
        Cx(s)
    }
}

impl std::ops::Deref for Cx {
    type Target = CgState;
    #[inline(always)]
    fn deref(&self) -> &CgState {
        // SAFETY: CG is a static, the module single-threaded, and a Cx
        // comes only from the unsafe Cx::entry (see there)
        unsafe { &*self.0 }
    }
}

impl std::ops::DerefMut for Cx {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut CgState {
        // SAFETY: as for deref
        unsafe { &mut *self.0 }
    }
}
