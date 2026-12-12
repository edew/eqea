//! g_main.c: the module's entry point (vmMain), the globals (level,
//! g_entities, g_clients, the cvars and their table), game init and
//! shutdown, the frame (G_RunFrame), ranks and scores, the intermission and
//! level exit rules, warmup and tournament handling, votes, and the
//! printing functions (G_Printf, G_Error, G_LogPrintf, and the Com_Printf
//! and Com_Error that q_shared and bg_* call).
//!
//! The module's state is [`Game`], taken at each engine entry ([`enter`]);
//! trap_DropClient and trap_BotUserCommand re-enter the module and park it
//! ([`park`]).
//!
//! "gamedate" is the C's `__DATE__`: build.rs passes the build date in the
//! same "Mmm dd yyyy" form (SOURCE_DATE_EPOCH, as GCC, when it is set).
//!
//! Found in the C:
//! - G_Printf, G_Error, Com_Printf, Com_Error and G_LogPrintf format with
//!   vsprintf into a 1024-byte buffer, which a longer message overruns.
//!   Here a longer message is cut to fit.
//! - CalculateRanks clears level.numteamVotingClients[0..TEAM_NUM_TEAMS],
//!   but the array has 2 entries: the C (GCC -O2, one 16-byte store) also
//!   zeroes the next two fields, level.spawning and level.numSpawnVars.
//!   Here those two are zeroed by name, so the effect is the same.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3core::global::{Entered, Global};

/// The game module's state: g_main.c's `level`, g_entities, g_clients, and
/// the module's other globals and function statics, in [`GAME`]. An engine
/// entry takes it ([`enter`]) and passes it down as `g`.
pub struct Game {
    /// g_entities: MAX_GENTITIES, allocated at the first entry and never
    /// resized. Empty while [lent](Game::lend) to the server.
    pub ents: Vec<gentity_t>,
    /// g_clients (level.clients): MAX_CLIENTS, as `ents`
    pub clients: Vec<gclient_t>,
    /// `ents` and `clients` are with the server (q3shared::lent)
    pub is_lent: bool,
    /// the box that carries them, kept for the next time
    spare: Option<Box<Lent>>,
    pub level: level_locals_t,
    /// the vmCvar_ts
    pub cv: GameCvars,
    /// gameCvarTable's modificationCounts (for tracking changes)
    pub cvarModificationCounts: [c_int; GAME_CVAR_TABLE_SIZE],
    /// the bots (ai_*.c)
    pub ai: Ai,
    /// g_mem's pool: how much of it G_Alloc has handed out
    pub allocPoint: c_int,
    /// the IP filters (at most MAX_IPFILTERS)
    pub ipFilters: Vec<ipFilter_t>,
    /// the shader remaps (at most MAX_SHADER_REMAPS)
    pub remappedShaders: Vec<shaderRemap_t>,
    /// G_MoverPush's saved positions (pushed[] and pushed_p), as a stack
    pub pushed: Vec<pushed_t>,
    pub teamgame: teamgame_t,
    #[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
    pub neutralObelisk: EntIdx,
    /// the bots' info strings (at most MAX_BOTS; counted in the G_Alloc pool)
    pub g_botInfos: Vec<CString>,
    /// the arenas' info strings (at most MAX_ARENAS; counted in the pool)
    pub g_arenaInfos: Vec<CString>,
    pub botSpawnQueue: [botSpawnQueue_t; BOT_SPAWN_QUEUE_DEPTH],
    pub checkminimumplayers_time: c_int,
    pub line: [c_char; MAX_STRING_CHARS as usize],
    /// player_die's `static` i
    pub player_die_i: c_int,
    pub itemRegistered: [qboolean; MAX_ITEMS as usize],
    pub podium1: EntIdx,
    pub podium2: EntIdx,
    pub podium3: EntIdx,
    pub lastMod: c_int,
    pub s_quadFactor: f32,
    pub wp_forward: vec3_t,
    pub wp_right: vec3_t,
    pub wp_up: vec3_t,
    pub wp_muzzle: vec3_t,
}

impl Game {
    const fn new() -> Self {
        Game {
            ents: Vec::new(),
            clients: Vec::new(),
            is_lent: false,
            spare: None,
            level: q3zero::zeroed(),
            cv: q3zero::zeroed(),
            cvarModificationCounts: [0; GAME_CVAR_TABLE_SIZE],
            ai: Ai::new(),
            allocPoint: 0,
            ipFilters: Vec::new(),
            remappedShaders: Vec::new(),
            pushed: Vec::new(),
            teamgame: q3zero::zeroed(),
            neutralObelisk: EntIdx::NONE,
            g_botInfos: Vec::new(),
            g_arenaInfos: Vec::new(),
            botSpawnQueue: [botSpawnQueue_t { clientNum: 0, spawnTime: 0 }; BOT_SPAWN_QUEUE_DEPTH],
            checkminimumplayers_time: 0,
            line: [0; MAX_STRING_CHARS as usize],
            player_die_i: 0,
            itemRegistered: [0; MAX_ITEMS as usize],
            podium1: EntIdx::NONE,
            podium2: EntIdx::NONE,
            podium3: EntIdx::NONE,
            lastMod: -1,
            s_quadFactor: 0.0,
            wp_forward: [0.0; 3],
            wp_right: [0.0; 3],
            wp_up: [0.0; 3],
            wp_muzzle: [0.0; 3],
        }
    }

    /// Lends `ents` and `clients` to the server (q3shared::lent), which
    /// reads and writes them while the module is idle and during any call
    /// into the engine that can reach the entities (a trace, a botlib
    /// move...). Does nothing if they are lent already.
    pub fn lend(&mut self) {
        if self.is_lent {
            return;
        }
        let mut b = self.spare.take().unwrap_or_default();
        std::mem::swap(&mut b.ents, &mut self.ents);
        std::mem::swap(&mut b.clients, &mut self.clients);
        self.is_lent = true;
        q3shared::lent::put(b);
    }

    /// Takes `ents` and `clients` back from the server
    pub fn reclaim(&mut self) {
        if !self.is_lent {
            return;
        }
        if let Some(b) = q3shared::lent::take() {
            if let Ok(mut b) = b.into_any().downcast::<Lent>() {
                std::mem::swap(&mut b.ents, &mut self.ents);
                std::mem::swap(&mut b.clients, &mut self.clients);
                self.spare = Some(b);
            }
        }
        self.is_lent = false;
    }

    /// At the first entry: g_entities and g_clients, all zero (the C's .bss)
    fn load(&mut self) {
        if self.ents.is_empty() {
            self.ents = vec![q3zero::zeroed(); MAX_GENTITIES as usize];
            self.clients = vec![q3zero::zeroed(); MAX_CLIENTS as usize];
        }
    }
}

/// `ents` and `clients` on their way to the server
#[derive(Default)]
struct Lent {
    ents: Vec<gentity_t>,
    clients: Vec<gclient_t>,
}

impl q3shared::lent::GameMemory for Lent {
    fn entity_capacity(&self) -> usize {
        self.ents.len()
    }
    fn client_capacity(&self) -> usize {
        self.clients.len()
    }
    fn entity(&self, n: usize) -> Option<sharedEntity_t> {
        self.ents.get(n).map(|e| sharedEntity_t { s: e.s, r: e.r })
    }
    fn set_entity(&mut self, n: usize, e: &sharedEntity_t) -> bool {
        let Some(g) = self.ents.get_mut(n) else { return false };
        g.s = e.s;
        g.r = e.r;
        true
    }
    fn client(&self, n: usize) -> Option<playerState_t> {
        self.clients.get(n).map(|c| c.ps)
    }
    fn set_client(&mut self, n: usize, p: &playerState_t) -> bool {
        let Some(c) = self.clients.get_mut(n) else { return false };
        c.ps = *p;
        true
    }
    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }
}

/// Runs `f`, a call into the engine that can reach the entities, with
/// `g.ents` and `g.clients` lent to the server for its length.
pub fn lent<R>(g: &mut Game, f: impl FnOnce() -> R) -> R {
    g.lend();
    struct Back<'a>(&'a mut Game);
    impl Drop for Back<'_> {
        fn drop(&mut self) {
            self.0.reclaim();
        }
    }
    let _back = Back(g);
    f()
}

/// Puts the module's globals back to their startup values, as id's dlclose
/// and the next dlopen did (VM_Create calls this before `set_imports`).
pub fn reset() {
    GAME.reset();
    PARKED.reset();
    q3shared::lent::take();
    super::g_mem::reset();
}

// all-zero is their state at load (the C's .bss)

q3core::global!(static GAME: Game = Game::new(););

/// What an engine entry holds: the state itself, or, when the server calls
/// back into the module while an outer call holds it (trap_DropClient,
/// trap_BotUserCommand), the state the outer call parked for it ([`park`]).
pub enum Entry {
    Owned(Entered<'static, Game>),
    Parked(Option<Box<Game>>),
}

impl std::ops::Deref for Entry {
    type Target = Game;
    fn deref(&self) -> &Game {
        match self {
            Entry::Owned(g) => g,
            Entry::Parked(b) => b.as_ref().unwrap(),
        }
    }
}
impl std::ops::DerefMut for Entry {
    fn deref_mut(&mut self) -> &mut Game {
        match self {
            Entry::Owned(g) => g,
            Entry::Parked(b) => b.as_mut().unwrap(),
        }
    }
}
impl Drop for Entry {
    fn drop(&mut self) {
        match self {
            Entry::Owned(g) => g.lend(),
            Entry::Parked(b) => {
                if let Some(g) = b.as_mut() {
                    g.lend();
                }
                *PARKED.enter() = b.take();
            }
        }
    }
}

// The state an outer call parked for a nested engine entry
q3core::global!(static PARKED: Option<Box<Game>> = None;);

/// The state at an entry point (GameExports' methods): exclusive for as
/// long as the guard lives. A nested entry gets the state parked by
/// [`park`]; any other second entry panics.
#[track_caller]
pub fn enter() -> Entry {
    match GAME.try_enter() {
        Some(mut g) => {
            g.reclaim();
            g.load();
            Entry::Owned(g)
        }
        None => {
            let mut b = PARKED.enter().take().expect("game entered twice: re-entrant use of the module's state");
            b.reclaim();
            Entry::Parked(Some(b))
        }
    }
}

/// Runs `f`, a call into the server that re-enters the module, with `g`
/// moved out (into the slot the nested entry takes it from) and moved back
/// after. The entities are lent to the server meanwhile, as the nested
/// entry takes them back and lends them again.
pub fn park<R>(g: &mut Game, f: impl FnOnce() -> R) -> R {
    g.lend();
    let mut parked = Box::new(Game::new());
    std::mem::swap(g, &mut *parked);
    *PARKED.enter() = Some(parked);
    struct Restore<'a>(&'a mut Game);
    impl Drop for Restore<'_> {
        fn drop(&mut self) {
            if let Some(mut b) = PARKED.enter().take() {
                std::mem::swap(self.0, &mut *b);
            }
            self.0.reclaim();
        }
    }
    let _restore = Restore(g);
    f()
}

#[derive(Copy, Clone)]
struct cvarTable_t {
    /// the vmCvar_t in GameCvars, if it has one
    vmCvar: Option<fn(&mut GameCvars) -> &mut vmCvar_t>,
    cvarName: &'static CStr,
    defaultString: &'static CStr,
    cvarFlags: c_int,
    trackChange: qboolean, // track this variable, and announce if changed
    teamShader: qboolean,  // track and if changed, update shader state
}

macro_rules! vm_cvars {
    ($($(#[$m:meta])* $name:ident),* $(,)?) => {
        /// The module's vmCvar_ts (g_main.c's, ai_main.c's, ai_dmq3.c's and
        /// g_bot.c's), in Game (`g.cv`): trap_Cvar_Register and
        /// trap_Cvar_Update write them through the `&mut` they are passed
        pub struct GameCvars {
            $(
                $(#[$m])*
                pub $name: vmCvar_t,
            )*
        }
        impl q3zero::Zeroed for GameCvars {
            #[allow(unused_doc_comments)]
            const ZERO: Self = GameCvars { $($(#[$m])* $name: <vmCvar_t as q3zero::Zeroed>::ZERO),* };
        }
    };
}

vm_cvars! {
    g_gametype,
    g_dmflags,
    g_fraglimit,
    g_timelimit,
    g_capturelimit,
    g_friendlyFire,
    g_password,
    g_needpass,
    g_maxclients,
    g_maxGameClients,
    g_dedicated,
    g_speed,
    g_gravity,
    g_cheats,
    g_knockback,
    g_quadfactor,
    g_forcerespawn,
    g_inactivity,
    g_debugMove,
    g_debugDamage,
    g_debugAlloc,
    g_weaponRespawn,
    g_weaponTeamRespawn,
    g_motd,
    g_synchronousClients,
    g_warmup,
    g_doWarmup,
    g_restarted,
    g_log,
    g_logSync,
    g_blood,
    g_podiumDist,
    g_podiumDrop,
    g_allowVote,
    g_teamAutoJoin,
    g_teamForceBalance,
    g_banIPs,
    g_filterBan,
    g_smoothClients,
    pmove_fixed,
    pmove_msec,
    g_rankings,
    g_listEntity,
    // ai_main.c's
    bot_thinktime,
    bot_memorydump,
    bot_saveroutingcache,
    bot_pause,
    bot_report,
    bot_testsolid,
    bot_testclusters,
    bot_developer,
    bot_interbreedchar,
    bot_interbreedbots,
    bot_interbreedcycle,
    bot_interbreedwrite,
    // ai_dmq3.c's
    bot_grapple,
    bot_rocketjump,
    bot_fastchat,
    bot_nochat,
    bot_testrchat,
    bot_challenge,
    bot_predictobstacles,
    g_spSkill,
    // g_bot.c's
    bot_minplayers,
    #[cfg(missionpack)] g_obeliskHealth,
    #[cfg(missionpack)] g_obeliskRegenPeriod,
    #[cfg(missionpack)] g_obeliskRegenAmount,
    #[cfg(missionpack)] g_obeliskRespawnDelay,
    #[cfg(missionpack)] g_cubeTimeout,
    #[cfg(missionpack)] g_redteam,
    #[cfg(missionpack)] g_blueteam,
    #[cfg(missionpack)] g_singlePlayer,
    #[cfg(missionpack)] g_enableDust,
    #[cfg(missionpack)] g_enableBreath,
    #[cfg(missionpack)] g_proxMineTimeout,
}

/// `{ &cvar, "name", "default", flags, 0, trackChange[, teamShader] }`
macro_rules! cv {
    ($v:expr, $name:literal, $def:expr, $flags:expr, $track:expr) => {
        cv!($v, $name, $def, $flags, $track, qfalse)
    };
    ($v:expr, $name:literal, $def:expr, $flags:expr, $track:expr, $shader:expr) => {
        cvarTable_t {
            vmCvar: $v,
            cvarName: match CStr::from_bytes_with_nul(concat!($name, "\0").as_bytes()) {
                Ok(c) => c,
                Err(_) => panic!("cvar name"),
            },
            defaultString: $def,
            cvarFlags: $flags,
            trackChange: $track,
            teamShader: $shader,
        }
    };
}

/// The C's `__DATE__` (build.rs)
const GAMEDATE: &CStr = match CStr::from_bytes_with_nul(concat!(env!("Q3GAME_DATE"), "\0").as_bytes()) {
    Ok(c) => c,
    Err(_) => panic!("Q3GAME_DATE"),
};

#[cfg(not(missionpack))]
const GAME_CVAR_TABLE_SIZE: usize = 46;
#[cfg(missionpack)]
const GAME_CVAR_TABLE_SIZE: usize = 57;

// bk001129 - made static to avoid aliasing
const gameCvarTable: [cvarTable_t; GAME_CVAR_TABLE_SIZE] = [
    // don't override the cheat state set by the system
    cv!(Some(|c: &mut GameCvars| &mut c.g_cheats), "sv_cheats", c"", 0, qfalse),
    // noset vars
    cv!(None, "gamename", GAMEVERSION, CVAR_SERVERINFO | CVAR_ROM, qfalse),
    cv!(None, "gamedate", GAMEDATE, CVAR_ROM, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_restarted), "g_restarted", c"0", CVAR_ROM, qfalse),
    cv!(None, "sv_mapname", c"", CVAR_SERVERINFO | CVAR_ROM, qfalse),
    // latched vars
    cv!(
        Some(|c: &mut GameCvars| &mut c.g_gametype),
        "g_gametype",
        c"0",
        CVAR_SERVERINFO | CVAR_USERINFO | CVAR_LATCH,
        qfalse
    ),
    cv!(
        Some(|c: &mut GameCvars| &mut c.g_maxclients),
        "sv_maxclients",
        c"8",
        CVAR_SERVERINFO | CVAR_LATCH | CVAR_ARCHIVE,
        qfalse
    ),
    cv!(
        Some(|c: &mut GameCvars| &mut c.g_maxGameClients),
        "g_maxGameClients",
        c"0",
        CVAR_SERVERINFO | CVAR_LATCH | CVAR_ARCHIVE,
        qfalse
    ),
    // change anytime vars
    cv!(Some(|c: &mut GameCvars| &mut c.g_dmflags), "dmflags", c"0", CVAR_SERVERINFO | CVAR_ARCHIVE, qtrue),
    cv!(
        Some(|c: &mut GameCvars| &mut c.g_fraglimit),
        "fraglimit",
        c"20",
        CVAR_SERVERINFO | CVAR_ARCHIVE | CVAR_NORESTART,
        qtrue
    ),
    cv!(
        Some(|c: &mut GameCvars| &mut c.g_timelimit),
        "timelimit",
        c"0",
        CVAR_SERVERINFO | CVAR_ARCHIVE | CVAR_NORESTART,
        qtrue
    ),
    cv!(
        Some(|c: &mut GameCvars| &mut c.g_capturelimit),
        "capturelimit",
        c"8",
        CVAR_SERVERINFO | CVAR_ARCHIVE | CVAR_NORESTART,
        qtrue
    ),
    cv!(
        Some(|c: &mut GameCvars| &mut c.g_synchronousClients),
        "g_synchronousClients",
        c"0",
        CVAR_SYSTEMINFO,
        qfalse
    ),
    cv!(Some(|c: &mut GameCvars| &mut c.g_friendlyFire), "g_friendlyFire", c"0", CVAR_ARCHIVE, qtrue),
    cv!(Some(|c: &mut GameCvars| &mut c.g_teamAutoJoin), "g_teamAutoJoin", c"0", CVAR_ARCHIVE, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_teamForceBalance), "g_teamForceBalance", c"0", CVAR_ARCHIVE, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_warmup), "g_warmup", c"20", CVAR_ARCHIVE, qtrue),
    cv!(Some(|c: &mut GameCvars| &mut c.g_doWarmup), "g_doWarmup", c"0", 0, qtrue),
    cv!(Some(|c: &mut GameCvars| &mut c.g_log), "g_log", c"games.log", CVAR_ARCHIVE, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_logSync), "g_logSync", c"0", CVAR_ARCHIVE, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_password), "g_password", c"", CVAR_USERINFO, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_banIPs), "g_banIPs", c"", CVAR_ARCHIVE, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_filterBan), "g_filterBan", c"1", CVAR_ARCHIVE, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_needpass), "g_needpass", c"0", CVAR_SERVERINFO | CVAR_ROM, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_dedicated), "dedicated", c"0", 0, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_speed), "g_speed", c"320", 0, qtrue),
    cv!(Some(|c: &mut GameCvars| &mut c.g_gravity), "g_gravity", c"800", 0, qtrue),
    cv!(Some(|c: &mut GameCvars| &mut c.g_knockback), "g_knockback", c"1000", 0, qtrue),
    cv!(Some(|c: &mut GameCvars| &mut c.g_quadfactor), "g_quadfactor", c"3", 0, qtrue),
    cv!(Some(|c: &mut GameCvars| &mut c.g_weaponRespawn), "g_weaponrespawn", c"5", 0, qtrue),
    cv!(Some(|c: &mut GameCvars| &mut c.g_weaponTeamRespawn), "g_weaponTeamRespawn", c"30", 0, qtrue),
    cv!(Some(|c: &mut GameCvars| &mut c.g_forcerespawn), "g_forcerespawn", c"20", 0, qtrue),
    cv!(Some(|c: &mut GameCvars| &mut c.g_inactivity), "g_inactivity", c"0", 0, qtrue),
    cv!(Some(|c: &mut GameCvars| &mut c.g_debugMove), "g_debugMove", c"0", 0, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_debugDamage), "g_debugDamage", c"0", 0, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_debugAlloc), "g_debugAlloc", c"0", 0, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_motd), "g_motd", c"", 0, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_blood), "com_blood", c"1", 0, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_podiumDist), "g_podiumDist", c"80", 0, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_podiumDrop), "g_podiumDrop", c"70", 0, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_allowVote), "g_allowVote", c"1", CVAR_ARCHIVE, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_listEntity), "g_listEntity", c"0", 0, qfalse),
    #[cfg(missionpack)]
    cv!(Some(|c: &mut GameCvars| &mut c.g_obeliskHealth), "g_obeliskHealth", c"2500", 0, qfalse),
    #[cfg(missionpack)]
    cv!(Some(|c: &mut GameCvars| &mut c.g_obeliskRegenPeriod), "g_obeliskRegenPeriod", c"1", 0, qfalse),
    #[cfg(missionpack)]
    cv!(Some(|c: &mut GameCvars| &mut c.g_obeliskRegenAmount), "g_obeliskRegenAmount", c"15", 0, qfalse),
    #[cfg(missionpack)]
    cv!(
        Some(|c: &mut GameCvars| &mut c.g_obeliskRespawnDelay),
        "g_obeliskRespawnDelay",
        c"10",
        CVAR_SERVERINFO,
        qfalse
    ),
    #[cfg(missionpack)]
    cv!(Some(|c: &mut GameCvars| &mut c.g_cubeTimeout), "g_cubeTimeout", c"30", 0, qfalse),
    #[cfg(missionpack)]
    cv!(
        Some(|c: &mut GameCvars| &mut c.g_redteam),
        "g_redteam",
        c"Stroggs",
        CVAR_ARCHIVE | CVAR_SERVERINFO | CVAR_USERINFO,
        qtrue,
        qtrue
    ),
    #[cfg(missionpack)]
    cv!(
        Some(|c: &mut GameCvars| &mut c.g_blueteam),
        "g_blueteam",
        c"Pagans",
        CVAR_ARCHIVE | CVAR_SERVERINFO | CVAR_USERINFO,
        qtrue,
        qtrue
    ),
    #[cfg(missionpack)]
    cv!(Some(|c: &mut GameCvars| &mut c.g_singlePlayer), "ui_singlePlayerActive", c"", 0, qfalse, qfalse),
    #[cfg(missionpack)]
    cv!(Some(|c: &mut GameCvars| &mut c.g_enableDust), "g_enableDust", c"0", CVAR_SERVERINFO, qtrue, qfalse),
    #[cfg(missionpack)]
    cv!(
        Some(|c: &mut GameCvars| &mut c.g_enableBreath),
        "g_enableBreath",
        c"0",
        CVAR_SERVERINFO,
        qtrue,
        qfalse
    ),
    #[cfg(missionpack)]
    cv!(Some(|c: &mut GameCvars| &mut c.g_proxMineTimeout), "g_proxMineTimeout", c"20000", 0, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_smoothClients), "g_smoothClients", c"1", 0, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.pmove_fixed), "pmove_fixed", c"0", CVAR_SYSTEMINFO, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.pmove_msec), "pmove_msec", c"8", CVAR_SYSTEMINFO, qfalse),
    cv!(Some(|c: &mut GameCvars| &mut c.g_rankings), "g_rankings", c"0", 0, qfalse),
];

/// vmMain: the server's calls into the module (q3shared's GameExports),
/// each an entry point: it takes the state ([`enter`]) and passes it down.
struct GameModule;

impl GameExports for GameModule {
    fn Init(&self, levelTime: c_int, randomSeed: c_int, restart: bool) {
        G_InitGame(levelTime, randomSeed, restart as c_int, &mut enter())
    }
    fn Shutdown(&self, restart: bool) {
        G_ShutdownGame(restart as c_int, &mut enter())
    }
    fn ClientConnect(&self, clientNum: c_int, firstTime: bool, isBot: bool) -> Option<CString> {
        ClientConnect(clientNum, firstTime as qboolean, isBot as qboolean, &mut enter())
    }
    fn ClientThink(&self, clientNum: c_int) {
        ClientThink(clientNum, &mut enter())
    }
    fn ClientUserinfoChanged(&self, clientNum: c_int) {
        ClientUserinfoChanged(clientNum, &mut enter())
    }
    fn ClientDisconnect(&self, clientNum: c_int) {
        ClientDisconnect(clientNum, &mut enter())
    }
    fn ClientBegin(&self, clientNum: c_int) {
        ClientBegin(clientNum, &mut enter())
    }
    fn ClientCommand(&self, clientNum: c_int) {
        ClientCommand(clientNum, &mut enter())
    }
    fn RunFrame(&self, levelTime: c_int) {
        G_RunFrame(levelTime, &mut enter())
    }
    fn ConsoleCommand(&self) -> bool {
        ConsoleCommand(&mut enter()) != 0
    }
    fn BotAIStartFrame(&self, time: c_int) -> c_int {
        BotAIStartFrame(time, &mut enter())
    }
}

/// How the engine enters the module (q3platform's native_module!)
pub const ENTRY: ModuleEntry = ModuleEntry::Game { set_imports, exports: &GameModule };

// G_Printf, G_Error, Com_Error, Com_Printf and G_LogPrintf (C variadics):
// the calls format at the call site (g_printf! ..., defined in mod.rs) and
// hand the message to these.

/// The C vsprintf'd into a 1024-byte buffer: the message cut to fit it (see
/// the module comment)
fn clip(msg: &CStr) -> CString {
    let mut text = [0 as c_char; 1024];
    Q_strncpyz(&mut text, msg);
    cstr(&text).to_owned()
}

/// G_Printf (g_printf!)
pub fn G_Printf(msg: &CStr) {
    trap_Printf(&clip(msg));
}

/// G_Error (g_error!)
pub fn G_Error(msg: &CStr) {
    trap_Error(&clip(msg));
}

//===================================================================

// #ifndef GAME_HARD_LINKED
// this is only here so the functions in q_shared.c and bg_*.c can link

/// Com_Printf (com_printf!, the module's)
pub fn Com_Printf(msg: &CStr) {
    g_printf!(c"%s", &clip(msg));
}

/*
=================
G_LogPrintf

Print to the logfile with a time stamp if it is open
=================
*/
/// G_LogPrintf (g_logprintf!): `msg` is what the C vsprintf'd after the
/// time stamp (into string + 7, cut to its 1024 - 7 bytes)
pub fn G_LogPrintf(msg: &CStr, g: &mut Game) {
    let mut string = [0 as c_char; 1024];
    let min: c_int;
    let tens: c_int;
    let mut sec: c_int;

    sec = g.level.time / 1000;

    min = sec / 60;
    sec -= min * 60;
    tens = sec / 10;
    sec -= tens * 10;

    com_sprintf!(&mut string, c"%3i:%i%i ", min, tens, sec);

    Q_strncpyz(&mut string[7..], msg);

    if g.cv.g_dedicated.integer != 0 {
        g_printf!(c"%s", cstr(&string[7..]));
    }

    if g.level.logFile == 0 {
        return;
    }

    trap_FS_Write(&string[..cstr(&string).to_bytes().len()], g.level.logFile);
}

/*
================
G_FindTeams

Chain together all entities with a matching team field.
Entity teams are used for item groups and multi-entity mover groups.

All but the first will have the FL_TEAMSLAVE flag set and teammaster field set
All but the last will have the teamchain field set to the next one
================
*/
pub fn G_FindTeams(g: &mut Game) {
    let mut i: c_int;
    let mut j: c_int;
    let mut c: c_int;
    let mut c2: c_int;

    c = 0;
    c2 = 0;
    i = 1;
    let mut e: usize = 1;
    while i < g.level.num_entities {
        'next: {
            if g.ents[e].inuse == 0 {
                break 'next;
            }
            let Some(team) = g.ents[e].team else {
                break 'next;
            };
            if g.ents[e].flags & FL_TEAMSLAVE != 0 {
                break 'next;
            }
            g.ents[e].teammaster = EntIdx::some(e);
            c += 1;
            c2 += 1;
            j = i + 1;
            let mut e2 = e + 1;
            while j < g.level.num_entities {
                'next2: {
                    if g.ents[e2].inuse == 0 {
                        break 'next2;
                    }
                    let Some(team2) = g.ents[e2].team else {
                        break 'next2;
                    };
                    if g.ents[e2].flags & FL_TEAMSLAVE != 0 {
                        break 'next2;
                    }
                    if team == team2 {
                        c2 += 1;
                        g.ents[e2].teamchain = g.ents[e].teamchain;
                        g.ents[e].teamchain = EntIdx::some(e2);
                        g.ents[e2].teammaster = EntIdx::some(e);
                        g.ents[e2].flags |= FL_TEAMSLAVE;

                        // make sure that targets only point at the master
                        if let Some(targetname) = g.ents[e2].targetname {
                            g.ents[e].targetname = Some(targetname);
                            g.ents[e2].targetname = None;
                        }
                    }
                }
                j += 1;
                e2 += 1;
            }
        }
        i += 1;
        e += 1;
    }

    g_printf!(c"%i teams with %i entities\n", c, c2);
}

#[cfg_attr(not(missionpack), allow(unused_variables))]
pub fn G_RemapTeamShaders(g: &mut Game) {
    #[cfg(missionpack)]
    {
        let mut string = [0 as c_char; 1024];
        let f: f32 = g.level.time as f32 * 0.001;
        com_sprintf!(&mut string, c"team_icon/%s_red", g.cv.g_redteam.string);
        AddRemap(c"textures/ctf2/redteam01", &cstr(&string), f, g);
        AddRemap(c"textures/ctf2/redteam02", &cstr(&string), f, g);
        com_sprintf!(&mut string, c"team_icon/%s_blue", g.cv.g_blueteam.string);
        AddRemap(c"textures/ctf2/blueteam01", &cstr(&string), f, g);
        AddRemap(c"textures/ctf2/blueteam02", &cstr(&string), f, g);
        trap_SetConfigstring(CS_SHADERSTATE, BuildShaderStateConfig(g).as_c_str());
    }
}

/*
=================
G_RegisterCvars
=================
*/
pub fn G_RegisterCvars(g: &mut Game) {
    let mut remapped: qboolean = qfalse;

    for (i, cv) in gameCvarTable.iter().enumerate() {
        let vmCvar = cv.vmCvar.map(|o| o(&mut g.cv));
        trap_Cvar_Register(vmCvar, cv.cvarName, cv.defaultString, cv.cvarFlags);
        if let Some(o) = cv.vmCvar {
            g.cvarModificationCounts[i] = o(&mut g.cv).modificationCount;
        }

        if cv.teamShader != 0 {
            remapped = qtrue;
        }
    }

    if remapped != 0 {
        G_RemapTeamShaders(g);
    }

    // check some things
    if g.cv.g_gametype.integer < 0 || g.cv.g_gametype.integer >= GT_MAX_GAME_TYPE {
        g_printf!(c"g_gametype %i is out of range, defaulting to 0\n", g.cv.g_gametype.integer);
        trap_Cvar_Set(c"g_gametype", c"0");
    }

    g.level.warmupModificationCount = g.cv.g_warmup.modificationCount;
}

/*
=================
G_UpdateCvars
=================
*/
pub fn G_UpdateCvars(g: &mut Game) {
    let mut remapped: qboolean = qfalse;

    for (i, cv) in gameCvarTable.iter().enumerate() {
        if let Some(o) = cv.vmCvar {
            let vmCvar = o(&mut g.cv);
            trap_Cvar_Update(vmCvar);

            if g.cvarModificationCounts[i] != vmCvar.modificationCount {
                g.cvarModificationCounts[i] = vmCvar.modificationCount;

                if cv.trackChange != 0 {
                    trap_SendServerCommand(
                        -1,
                        &va!(c"print \"Server: %s changed to %s\n\"", cv.cvarName, vmCvar.string),
                    );
                }

                if cv.teamShader != 0 {
                    remapped = qtrue;
                }
            }
        }
    }

    if remapped != 0 {
        G_RemapTeamShaders(g);
    }
}

/*
============
G_InitGame

============
*/
pub fn G_InitGame(levelTime: c_int, randomSeed: c_int, restart: c_int, g: &mut Game) {
    let mut i: c_int;

    g_printf!(c"------- Game Initialization -------\n");
    g_printf!(c"gamename: %s\n", GAMEVERSION);
    g_printf!(c"gamedate: %s\n", GAMEDATE);

    srand(randomSeed as u32);

    G_RegisterCvars(g);

    G_ProcessIPBans(g);

    G_InitMemory(g);

    // set some level globals
    g.level = q3zero::zeroed();
    g.level.time = levelTime;
    g.level.startTime = levelTime;

    g.level.snd_fry = G_SoundIndex(c"sound/player/fry.wav"); // FIXME standing in lava / slime

    if g.cv.g_gametype.integer != GT_SINGLE_PLAYER && g.cv.g_log.string[0] != 0 {
        if g.cv.g_logSync.integer != 0 {
            trap_FS_FOpenFile(&cstr(&g.cv.g_log.string), &mut g.level.logFile, FS_APPEND_SYNC);
        } else {
            trap_FS_FOpenFile(&cstr(&g.cv.g_log.string), &mut g.level.logFile, FS_APPEND);
        }
        if g.level.logFile == 0 {
            g_printf!(c"WARNING: Couldn't open logfile: %s\n", g.cv.g_log.string);
        } else {
            let mut serverinfo = [0 as c_char; MAX_INFO_STRING as usize];

            trap_GetServerinfo(&mut serverinfo);

            g_logprintf!(g, c"------------------------------------------------------------\n");
            g_logprintf!(g, c"InitGame: %s\n", serverinfo);
        }
    } else {
        g_printf!(c"Not logging to disk.\n");
    }

    G_InitWorldSession(g);

    // initialize all entities for this game
    g.ents.fill(q3zero::zeroed());

    // initialize all clients for this game
    g.level.maxclients = g.cv.g_maxclients.integer;
    g.clients.fill(q3zero::zeroed());

    // set client fields on player ents
    i = 0;
    while i < g.level.maxclients {
        g.ents[i as usize].client = EntIdx::some(i as usize);
        i += 1;
    }

    // always leave room for the max number of clients,
    // even if they aren't all used, so numbers inside that
    // range are NEVER anything but clients
    g.level.num_entities = MAX_CLIENTS;

    // let the server system know where the entites are
    trap_LocateGameData(g);

    // reserve some spots for dead player bodies
    InitBodyQue(g);

    ClearRegisteredItems(g);

    // parse the key/value pairs and spawn gentities
    G_SpawnEntitiesFromString(g);

    // general initialization
    G_FindTeams(g);

    // make sure we have flags for CTF, etc
    if g.cv.g_gametype.integer >= GT_TEAM {
        G_CheckTeamItems(g);
    }

    SaveRegisteredItems(g);

    g_printf!(c"-----------------------------------\n");

    if g.cv.g_gametype.integer == GT_SINGLE_PLAYER || trap_Cvar_VariableIntegerValue(c"com_buildScript") != 0 {
        G_ModelIndex(SP_PODIUM_MODEL);
        G_SoundIndex(c"sound/player/gurp1.wav");
        G_SoundIndex(c"sound/player/gurp2.wav");
    }

    if trap_Cvar_VariableIntegerValue(c"bot_enable") != 0 {
        BotAISetup(restart, g);
        BotAILoadMap(restart, g);
        G_InitBots(restart as qboolean, g);
    }

    G_RemapTeamShaders(g);
}

/*
=================
G_ShutdownGame
=================
*/
pub fn G_ShutdownGame(restart: c_int, g: &mut Game) {
    g_printf!(c"==== ShutdownGame ====\n");

    if g.level.logFile != 0 {
        g_logprintf!(g, c"ShutdownGame:\n");
        g_logprintf!(g, c"------------------------------------------------------------\n");
        trap_FS_FCloseFile(g.level.logFile);
    }

    // write all the client session data so we can get it back
    G_WriteSessionData(g);

    if trap_Cvar_VariableIntegerValue(c"bot_enable") != 0 {
        BotAIShutdown(restart, g);
    }
}

/*
========================================================================

PLAYER COUNTING / SCORE SORTING

========================================================================
*/

/*
=============
AddTournamentPlayer

If there are less than two tournament players, put a
spectator in the game and restart
=============
*/
pub fn AddTournamentPlayer(g: &mut Game) {
    let mut i: c_int;
    let mut nextInLine: Option<usize>;

    if g.level.numPlayingClients >= 2 {
        return;
    }

    // never change during intermission
    if g.level.intermissiontime != 0 {
        return;
    }

    nextInLine = None;

    i = 0;
    while i < g.level.maxclients {
        let client = i as usize;
        i += 1;
        if g.clients[client].pers.connected != CON_CONNECTED {
            continue;
        }
        if g.clients[client].sess.sessionTeam != TEAM_SPECTATOR {
            continue;
        }
        // never select the dedicated follow or scoreboard clients
        if g.clients[client].sess.spectatorState == SPECTATOR_SCOREBOARD || g.clients[client].sess.spectatorClient < 0 {
            continue;
        }

        if nextInLine.is_none()
            || g.clients[client].sess.spectatorTime < g.clients[nextInLine.unwrap()].sess.spectatorTime
        {
            nextInLine = Some(client);
        }
    }

    let Some(nextInLine) = nextInLine else {
        return;
    };

    g.level.warmupTime = -1;

    // set them to free-for-all team
    SetTeam(nextInLine, c"f", g);
}

/*
=======================
RemoveTournamentLoser

Make the loser a spectator at the back of the line
=======================
*/
pub fn RemoveTournamentLoser(g: &mut Game) {
    let clientNum: c_int;

    if g.level.numPlayingClients != 2 {
        return;
    }

    clientNum = g.level.sortedClients[1];

    if g.clients[clientNum as usize].pers.connected != CON_CONNECTED {
        return;
    }

    // make them a spectator
    SetTeam(clientNum as usize, c"s", g);
}

/*
=======================
AdjustTournamentScores
=======================
*/
pub fn AdjustTournamentScores(g: &mut Game) {
    let mut clientNum: c_int;

    clientNum = g.level.sortedClients[0];
    if g.clients[clientNum as usize].pers.connected == CON_CONNECTED {
        let sess = &mut g.clients[clientNum as usize].sess;
        sess.wins = sess.wins.wrapping_add(1);
        ClientUserinfoChanged(clientNum, g);
    }

    clientNum = g.level.sortedClients[1];
    if g.clients[clientNum as usize].pers.connected == CON_CONNECTED {
        let sess = &mut g.clients[clientNum as usize].sess;
        sess.losses = sess.losses.wrapping_add(1);
        ClientUserinfoChanged(clientNum, g);
    }
}

/*
=============
SortRanks

=============
*/
/// qsort's comparator on level.sortedClients' client numbers (CalculateRanks
/// sorts with a stable sort, as glibc's qsort, a merge sort, did)
pub fn SortRanks(a: &c_int, b: &c_int, g: &Game) -> c_int {
    let ca = &g.clients[*a as usize];
    let cb = &g.clients[*b as usize];

    // sort special clients last
    if ca.sess.spectatorState == SPECTATOR_SCOREBOARD || ca.sess.spectatorClient < 0 {
        return 1;
    }
    if cb.sess.spectatorState == SPECTATOR_SCOREBOARD || cb.sess.spectatorClient < 0 {
        return -1;
    }

    // then connecting clients
    if ca.pers.connected == CON_CONNECTING {
        return 1;
    }
    if cb.pers.connected == CON_CONNECTING {
        return -1;
    }

    // then spectators
    if ca.sess.sessionTeam == TEAM_SPECTATOR && cb.sess.sessionTeam == TEAM_SPECTATOR {
        if ca.sess.spectatorTime < cb.sess.spectatorTime {
            return -1;
        }
        if ca.sess.spectatorTime > cb.sess.spectatorTime {
            return 1;
        }
        return 0;
    }
    if ca.sess.sessionTeam == TEAM_SPECTATOR {
        return 1;
    }
    if cb.sess.sessionTeam == TEAM_SPECTATOR {
        return -1;
    }

    // then sort by score
    if ca.ps.persistant[PERS_SCORE as usize] > cb.ps.persistant[PERS_SCORE as usize] {
        return -1;
    }
    if ca.ps.persistant[PERS_SCORE as usize] < cb.ps.persistant[PERS_SCORE as usize] {
        return 1;
    }
    0
}

/// glibc's qsort, a merge sort (msort.c): stable, and for a comparator
/// that is not a consistent order (SortRanks is not one) the order it
/// produces is this one's, which `sort_by` does not promise
fn qsort_msort(v: &mut [c_int], cmp: &dyn Fn(&c_int, &c_int) -> c_int) {
    let n = v.len();
    if n <= 1 {
        return;
    }
    let n1 = n / 2;
    let n2 = n - n1;
    qsort_msort(&mut v[..n1], cmp);
    qsort_msort(&mut v[n1..], cmp);
    let mut tmp: Vec<c_int> = Vec::with_capacity(n);
    let (mut i1, mut i2) = (0usize, n1);
    while i1 < n1 && i2 < n1 + n2 {
        if cmp(&v[i1], &v[i2]) <= 0 {
            tmp.push(v[i1]);
            i1 += 1;
        } else {
            tmp.push(v[i2]);
            i2 += 1;
        }
    }
    while i1 < n1 {
        tmp.push(v[i1]);
        i1 += 1;
    }
    // (the rest of the second half is already in place)
    let m = tmp.len();
    v[..m].copy_from_slice(&tmp);
}

/*
============
CalculateRanks

Recalculates the score ranks of all players
This will be called on every client connect, begin, disconnect, death,
and team change.
============
*/
pub fn CalculateRanks(g: &mut Game) {
    let mut i: c_int;
    let mut rank: c_int;
    let mut score: c_int;
    let mut newScore: c_int;

    g.level.follow1 = -1;
    g.level.follow2 = -1;
    g.level.numConnectedClients = 0;
    g.level.numNonSpectatorClients = 0;
    g.level.numPlayingClients = 0;
    g.level.numVotingClients = 0; // don't count bots
                                  // for ( i = 0; i < TEAM_NUM_TEAMS; i++ ) level.numteamVotingClients[i] = 0;
                                  // numteamVotingClients has 2 entries, so the C also zeroes the two
                                  // fields after it (see the module doc)
    g.level.numteamVotingClients[0] = 0;
    g.level.numteamVotingClients[1] = 0;
    g.level.spawning = qfalse;
    g.level.numSpawnVars = 0;
    i = 0;
    while i < g.level.maxclients {
        if g.clients[i as usize].pers.connected != CON_DISCONNECTED {
            g.level.sortedClients[g.level.numConnectedClients as usize] = i;
            g.level.numConnectedClients += 1;

            if g.clients[i as usize].sess.sessionTeam != TEAM_SPECTATOR {
                g.level.numNonSpectatorClients += 1;

                // decide if this should be auto-followed
                if g.clients[i as usize].pers.connected == CON_CONNECTED {
                    g.level.numPlayingClients += 1;
                    if g.ents[i as usize].r.svFlags & SVF_BOT == 0 {
                        g.level.numVotingClients += 1;
                        if g.clients[i as usize].sess.sessionTeam == TEAM_RED {
                            g.level.numteamVotingClients[0] += 1;
                        } else if g.clients[i as usize].sess.sessionTeam == TEAM_BLUE {
                            g.level.numteamVotingClients[1] += 1;
                        }
                    }
                    if g.level.follow1 == -1 {
                        g.level.follow1 = i;
                    } else if g.level.follow2 == -1 {
                        g.level.follow2 = i;
                    }
                }
            }
        }
        i += 1;
    }

    let mut sorted = g.level.sortedClients;
    qsort_msort(&mut sorted[..g.level.numConnectedClients as usize], &|a, b| SortRanks(a, b, g));
    g.level.sortedClients = sorted;

    // set the rank value for all clients that are connected and not spectators
    if g.cv.g_gametype.integer >= GT_TEAM {
        // in team games, rank is just the order of the teams, 0=red, 1=blue, 2=tied
        i = 0;
        while i < g.level.numConnectedClients {
            let cl = g.level.sortedClients[i as usize] as usize;
            if g.level.teamScores[TEAM_RED as usize] == g.level.teamScores[TEAM_BLUE as usize] {
                g.clients[cl].ps.persistant[PERS_RANK as usize] = 2;
            } else if g.level.teamScores[TEAM_RED as usize] > g.level.teamScores[TEAM_BLUE as usize] {
                g.clients[cl].ps.persistant[PERS_RANK as usize] = 0;
            } else {
                g.clients[cl].ps.persistant[PERS_RANK as usize] = 1;
            }
            i += 1;
        }
    } else {
        rank = -1;
        score = 0;
        i = 0;
        while i < g.level.numPlayingClients {
            let cl = g.level.sortedClients[i as usize] as usize;
            newScore = g.clients[cl].ps.persistant[PERS_SCORE as usize];
            if i == 0 || newScore != score {
                rank = i;
                // assume we aren't tied until the next client is checked
                g.clients[g.level.sortedClients[i as usize] as usize].ps.persistant[PERS_RANK as usize] = rank;
            } else {
                // we are tied with the previous client
                g.clients[g.level.sortedClients[(i - 1) as usize] as usize].ps.persistant[PERS_RANK as usize] =
                    rank | RANK_TIED_FLAG;
                g.clients[g.level.sortedClients[i as usize] as usize].ps.persistant[PERS_RANK as usize] =
                    rank | RANK_TIED_FLAG;
            }
            score = newScore;
            if g.cv.g_gametype.integer == GT_SINGLE_PLAYER && g.level.numPlayingClients == 1 {
                g.clients[g.level.sortedClients[i as usize] as usize].ps.persistant[PERS_RANK as usize] =
                    rank | RANK_TIED_FLAG;
            }
            i += 1;
        }
    }

    // set the CS_SCORES1/2 configstrings, which will be visible to everyone
    if g.cv.g_gametype.integer >= GT_TEAM {
        trap_SetConfigstring(CS_SCORES1, &*va!(c"%i", g.level.teamScores[TEAM_RED as usize]));
        trap_SetConfigstring(CS_SCORES2, &*va!(c"%i", g.level.teamScores[TEAM_BLUE as usize]));
    } else if g.level.numConnectedClients == 0 {
        trap_SetConfigstring(CS_SCORES1, &*va!(c"%i", SCORE_NOT_PRESENT));
        trap_SetConfigstring(CS_SCORES2, &*va!(c"%i", SCORE_NOT_PRESENT));
    } else if g.level.numConnectedClients == 1 {
        trap_SetConfigstring(
            CS_SCORES1,
            &*va!(c"%i", g.clients[g.level.sortedClients[0] as usize].ps.persistant[PERS_SCORE as usize]),
        );
        trap_SetConfigstring(CS_SCORES2, &*va!(c"%i", SCORE_NOT_PRESENT));
    } else {
        trap_SetConfigstring(
            CS_SCORES1,
            &*va!(c"%i", g.clients[g.level.sortedClients[0] as usize].ps.persistant[PERS_SCORE as usize]),
        );
        trap_SetConfigstring(
            CS_SCORES2,
            &*va!(c"%i", g.clients[g.level.sortedClients[1] as usize].ps.persistant[PERS_SCORE as usize]),
        );
    }

    // see if it is time to end the level
    CheckExitRules(g);

    // if we are at the intermission, send the new info to everyone
    if g.level.intermissiontime != 0 {
        SendScoreboardMessageToAllClients(g);
    }
}

/*
========================================================================

MAP CHANGING

========================================================================
*/

/*
========================
SendScoreboardMessageToAllClients

Do this at BeginIntermission time and whenever ranks are recalculated
due to enters/exits/forced team changes
========================
*/
pub fn SendScoreboardMessageToAllClients(g: &mut Game) {
    let mut i: c_int;

    i = 0;
    while i < g.level.maxclients {
        if g.clients[i as usize].pers.connected == CON_CONNECTED {
            DeathmatchScoreboardMessage(i as usize, g);
        }
        i += 1;
    }
}

/*
========================
MoveClientToIntermission

When the intermission starts, this will be called for all players.
If a new client connects, this will be called after the spawn function.
========================
*/
pub fn MoveClientToIntermission(ent: EntNum, g: &mut Game) {
    let client = g.ents[ent].client.n();
    // take out of follow mode if needed
    if g.clients[client].sess.spectatorState == SPECTATOR_FOLLOW {
        StopFollowing(ent, g);
    }

    // move to the spot
    VectorCopy(&g.level.intermission_origin, &mut g.ents[ent].s.origin);
    let cl = &mut g.clients[client];
    VectorCopy(&g.level.intermission_origin, &mut cl.ps.origin);
    VectorCopy(&g.level.intermission_angle, &mut cl.ps.viewangles);
    cl.ps.pm_type = PM_INTERMISSION;

    // clean up powerup info
    cl.ps.powerups.fill(0);

    cl.ps.eFlags = 0;
    let e = &mut g.ents[ent];
    e.s.eFlags = 0;
    e.s.eType = ET_GENERAL;
    e.s.modelindex = 0;
    e.s.loopSound = 0;
    e.s.event = 0;
    e.r.contents = 0;
}

/*
==================
FindIntermissionPoint

This is also used for spectator spawns
==================
*/
pub fn FindIntermissionPoint(g: &mut Game) {
    let mut dir: vec3_t = [0.0; 3];

    // find the intermission spot
    let ent = G_Find(None, |e| e.classname, c"info_player_intermission", g);
    match ent {
        None => {
            // the map creator forgot to put in an intermission point...
            let mut origin = g.level.intermission_origin;
            let mut angles = g.level.intermission_angle;
            SelectSpawnPoint(&vec3_origin, &mut origin, &mut angles, g);
            g.level.intermission_origin = origin;
            g.level.intermission_angle = angles;
        }
        Some(ent) => {
            VectorCopy(&g.ents[ent].s.origin, &mut g.level.intermission_origin);
            VectorCopy(&g.ents[ent].s.angles, &mut g.level.intermission_angle);
            // if it has a target, look towards it
            if let Some(target_name) = g.ents[ent].target {
                if let Some(target) = G_PickTarget(Some(target_name), g) {
                    VectorSubtract(&g.ents[target].s.origin, &g.level.intermission_origin, &mut dir);
                    vectoangles(&dir, &mut g.level.intermission_angle);
                }
            }
        }
    }
}

/*
==================
BeginIntermission
==================
*/
pub fn BeginIntermission(g: &mut Game) {
    let mut i: c_int;

    if g.level.intermissiontime != 0 {
        return; // already active
    }

    // if in tournement mode, change the wins / losses
    if g.cv.g_gametype.integer == GT_TOURNAMENT {
        AdjustTournamentScores(g);
    }

    g.level.intermissiontime = g.level.time;
    FindIntermissionPoint(g);

    #[cfg(missionpack)]
    {
        if g.cv.g_singlePlayer.integer != 0 {
            trap_Cvar_Set(c"ui_singlePlayerActive", c"0");
            UpdateTournamentInfo(g);
        }
    }
    #[cfg(not(missionpack))]
    {
        // if single player game
        if g.cv.g_gametype.integer == GT_SINGLE_PLAYER {
            UpdateTournamentInfo(g);
            SpawnModelsOnVictoryPads(g);
        }
    }

    // move all clients to the intermission point
    i = 0;
    while i < g.level.maxclients {
        let client = i as usize;
        i += 1;
        if g.ents[client].inuse == 0 {
            continue;
        }
        // respawn if dead
        if g.ents[client].health <= 0 {
            respawn(client, g);
        }
        MoveClientToIntermission(client, g);
    }

    // send the current scoring to all clients
    SendScoreboardMessageToAllClients(g);
}

/*
=============
ExitLevel

When the intermission has been exited, the server is either killed
or moved to a new level based on the "nextmap" cvar

=============
*/
pub fn ExitLevel(g: &mut Game) {
    let mut i: c_int;

    //bot interbreeding
    BotInterbreedEndMatch(g);

    // if we are running a tournement map, kick the loser to spectator status,
    // which will automatically grab the next spectator and restart
    if g.cv.g_gametype.integer == GT_TOURNAMENT {
        if g.level.restarted == 0 {
            RemoveTournamentLoser(g);
            trap_SendConsoleCommand(EXEC_APPEND as c_int, c"map_restart 0\n");
            g.level.restarted = qtrue;
            g.level.intermissiontime = 0;
        }
        return;
    }

    trap_SendConsoleCommand(EXEC_APPEND as c_int, c"vstr nextmap\n");
    g.level.intermissiontime = 0;

    // reset all the scores so we don't enter the intermission again
    g.level.teamScores[TEAM_RED as usize] = 0;
    g.level.teamScores[TEAM_BLUE as usize] = 0;
    i = 0;
    while i < g.cv.g_maxclients.integer {
        let cl = &mut g.clients[i as usize];
        i += 1;
        if cl.pers.connected != CON_CONNECTED {
            continue;
        }
        cl.ps.persistant[PERS_SCORE as usize] = 0;
    }

    // we need to do this here before chaning to CON_CONNECTING
    G_WriteSessionData(g);

    // change all client states to connecting, so the early players into the
    // next level will know the others aren't done reconnecting
    i = 0;
    while i < g.cv.g_maxclients.integer {
        if g.clients[i as usize].pers.connected == CON_CONNECTED {
            g.clients[i as usize].pers.connected = CON_CONNECTING;
        }
        i += 1;
    }
}

/*
================
LogExit

Append information about this game to the log file
================
*/
pub fn LogExit(string: &CStr, g: &mut Game) {
    let mut i: c_int;
    let mut numSorted: c_int;
    #[cfg(missionpack)] // bk001205
    let mut won: qboolean = qtrue;
    g_logprintf!(g, c"Exit: %s\n", string);

    g.level.intermissionQueued = g.level.time;

    // this will keep the clients from playing any voice sounds
    // that will get cut off when the queued intermission starts
    trap_SetConfigstring(CS_INTERMISSION, c"1");

    // don't send more than 32 scores (FIXME?)
    numSorted = g.level.numConnectedClients;
    if numSorted > 32 {
        numSorted = 32;
    }

    if g.cv.g_gametype.integer >= GT_TEAM {
        g_logprintf!(
            g,
            c"red:%i  blue:%i\n",
            g.level.teamScores[TEAM_RED as usize],
            g.level.teamScores[TEAM_BLUE as usize],
        );
    }

    i = 0;
    while i < numSorted {
        let ping: c_int;

        let cl = g.level.sortedClients[i as usize] as usize;
        i += 1;

        if g.clients[cl].sess.sessionTeam == TEAM_SPECTATOR {
            continue;
        }
        if g.clients[cl].pers.connected == CON_CONNECTING {
            continue;
        }

        ping = if g.clients[cl].ps.ping < 999 { g.clients[cl].ps.ping } else { 999 };

        g_logprintf!(
            g,
            c"score: %i  ping: %i  client: %i %s\n",
            g.clients[cl].ps.persistant[PERS_SCORE as usize],
            ping,
            g.level.sortedClients[(i - 1) as usize],
            g.clients[cl].pers.netname,
        );
        #[cfg(missionpack)]
        {
            if g.cv.g_singlePlayer.integer != 0 && g.cv.g_gametype.integer == GT_TOURNAMENT {
                if g.ents[cl].r.svFlags & SVF_BOT != 0 && g.clients[cl].ps.persistant[PERS_RANK as usize] == 0 {
                    won = qfalse;
                }
            }
        }
    }

    #[cfg(missionpack)]
    {
        if g.cv.g_singlePlayer.integer != 0 {
            if g.cv.g_gametype.integer >= GT_CTF {
                won = (g.level.teamScores[TEAM_RED as usize] > g.level.teamScores[TEAM_BLUE as usize]) as qboolean;
            }
            trap_SendConsoleCommand(EXEC_APPEND as c_int, if won != 0 { c"spWin\n" } else { c"spLose\n" });
        }
    }
}

/*
=================
CheckIntermissionExit

The level will stay at the intermission for a minimum of 5 seconds
If all players wish to continue, the level will then exit.
If one or more players have not acknowledged the continue, the game will
wait 10 seconds before going on.
=================
*/
pub fn CheckIntermissionExit(g: &mut Game) {
    let mut ready: c_int;
    let mut notReady: c_int;
    let mut i: c_int;
    let mut readyMask: c_int;

    if g.cv.g_gametype.integer == GT_SINGLE_PLAYER {
        return;
    }

    // see which players are ready
    ready = 0;
    notReady = 0;
    readyMask = 0;
    i = 0;
    while i < g.cv.g_maxclients.integer {
        let cl = &g.clients[i as usize];
        'next: {
            if cl.pers.connected != CON_CONNECTED {
                break 'next;
            }
            if g.ents[cl.ps.clientNum as usize].r.svFlags & SVF_BOT != 0 {
                break 'next;
            }

            if cl.readyToExit != 0 {
                ready += 1;
                if i < 16 {
                    readyMask |= 1 << i;
                }
            } else {
                notReady += 1;
            }
        }
        i += 1;
    }

    // copy the readyMask to each player's stats so
    // it can be displayed on the scoreboard
    i = 0;
    while i < g.cv.g_maxclients.integer {
        let cl = &mut g.clients[i as usize];
        i += 1;
        if cl.pers.connected != CON_CONNECTED {
            continue;
        }
        cl.ps.stats[STAT_CLIENTS_READY as usize] = readyMask;
    }

    // never exit in less than five seconds
    if g.level.time < g.level.intermissiontime.wrapping_add(5000) {
        return;
    }

    // if nobody wants to go, clear timer
    if ready == 0 {
        g.level.readyToExit = qfalse;
        return;
    }

    // if everyone wants to go, go now
    if notReady == 0 {
        ExitLevel(g);
        return;
    }

    // the first person to ready starts the ten second timeout
    if g.level.readyToExit == 0 {
        g.level.readyToExit = qtrue;
        g.level.exitTime = g.level.time;
    }

    // if we have waited ten seconds since at least one player
    // wanted to exit, go ahead
    if g.level.time < g.level.exitTime.wrapping_add(10000) {
        return;
    }

    ExitLevel(g);
}

/*
=============
ScoreIsTied
=============
*/
pub fn ScoreIsTied(g: &mut Game) -> qboolean {
    let a: c_int;
    let b: c_int;

    if g.level.numPlayingClients < 2 {
        return qfalse;
    }

    if g.cv.g_gametype.integer >= GT_TEAM {
        return (g.level.teamScores[TEAM_RED as usize] == g.level.teamScores[TEAM_BLUE as usize]) as qboolean;
    }

    a = g.clients[g.level.sortedClients[0] as usize].ps.persistant[PERS_SCORE as usize];
    b = g.clients[g.level.sortedClients[1] as usize].ps.persistant[PERS_SCORE as usize];

    (a == b) as qboolean
}

/*
=================
CheckExitRules

There will be a delay between the time the exit is qualified for
and the time everyone is moved to the intermission spot, so you
can see the last frag.
=================
*/
pub fn CheckExitRules(g: &mut Game) {
    let mut i: c_int;
    // if at the intermission, wait for all non-bots to
    // signal ready, then go to next level
    if g.level.intermissiontime != 0 {
        CheckIntermissionExit(g);
        return;
    }

    if g.level.intermissionQueued != 0 {
        #[cfg(missionpack)]
        {
            let time: c_int =
                if g.cv.g_singlePlayer.integer != 0 { SP_INTERMISSION_DELAY_TIME } else { INTERMISSION_DELAY_TIME };
            if g.level.time.wrapping_sub(g.level.intermissionQueued) >= time {
                g.level.intermissionQueued = 0;
                BeginIntermission(g);
            }
        }
        #[cfg(not(missionpack))]
        {
            if g.level.time.wrapping_sub(g.level.intermissionQueued) >= INTERMISSION_DELAY_TIME {
                g.level.intermissionQueued = 0;
                BeginIntermission(g);
            }
        }
        return;
    }

    // check for sudden death
    if ScoreIsTied(g) != 0 {
        // always wait for sudden death
        return;
    }

    if g.cv.g_timelimit.integer != 0 && g.level.warmupTime == 0 {
        if g.level.time.wrapping_sub(g.level.startTime) >= g.cv.g_timelimit.integer.wrapping_mul(60000) {
            trap_SendServerCommand(-1, c"print \"Timelimit hit.\n\"");
            LogExit(c"Timelimit hit.", g);
            return;
        }
    }

    if g.level.numPlayingClients < 2 {
        return;
    }

    if g.cv.g_gametype.integer < GT_CTF && g.cv.g_fraglimit.integer != 0 {
        if g.level.teamScores[TEAM_RED as usize] >= g.cv.g_fraglimit.integer {
            trap_SendServerCommand(-1, c"print \"Red hit the fraglimit.\n\"");
            LogExit(c"Fraglimit hit.", g);
            return;
        }

        if g.level.teamScores[TEAM_BLUE as usize] >= g.cv.g_fraglimit.integer {
            trap_SendServerCommand(-1, c"print \"Blue hit the fraglimit.\n\"");
            LogExit(c"Fraglimit hit.", g);
            return;
        }

        i = 0;
        while i < g.cv.g_maxclients.integer {
            let cl = i as usize;
            i += 1;
            if g.clients[cl].pers.connected != CON_CONNECTED {
                continue;
            }
            if g.clients[cl].sess.sessionTeam != TEAM_FREE {
                continue;
            }

            if g.clients[cl].ps.persistant[PERS_SCORE as usize] >= g.cv.g_fraglimit.integer {
                LogExit(c"Fraglimit hit.", g);
                trap_SendServerCommand(
                    -1,
                    &va!(c"print \"%s^7 hit the fraglimit.\n\"", g.clients[cl].pers.netname),
                );
                return;
            }
        }
    }

    if g.cv.g_gametype.integer >= GT_CTF && g.cv.g_capturelimit.integer != 0 {
        if g.level.teamScores[TEAM_RED as usize] >= g.cv.g_capturelimit.integer {
            trap_SendServerCommand(-1, c"print \"Red hit the capturelimit.\n\"");
            LogExit(c"Capturelimit hit.", g);
            return;
        }

        if g.level.teamScores[TEAM_BLUE as usize] >= g.cv.g_capturelimit.integer {
            trap_SendServerCommand(-1, c"print \"Blue hit the capturelimit.\n\"");
            LogExit(c"Capturelimit hit.", g);
            return;
        }
    }
}

/*
========================================================================

FUNCTIONS CALLED EVERY FRAME

========================================================================
*/

/*
=============
CheckTournament

Once a frame, check for changes in tournement player state
=============
*/
pub fn CheckTournament(g: &mut Game) {
    // check because we run 3 game frames before calling Connect and/or ClientBegin
    // for clients on a map_restart
    if g.level.numPlayingClients == 0 {
        return;
    }

    if g.cv.g_gametype.integer == GT_TOURNAMENT {
        // pull in a spectator if needed
        if g.level.numPlayingClients < 2 {
            AddTournamentPlayer(g);
        }

        // if we don't have two players, go back to "waiting for players"
        if g.level.numPlayingClients != 2 {
            if g.level.warmupTime != -1 {
                g.level.warmupTime = -1;
                trap_SetConfigstring(CS_WARMUP, &*va!(c"%i", g.level.warmupTime));
                g_logprintf!(g, c"Warmup:\n");
            }
            return;
        }

        if g.level.warmupTime == 0 {
            return;
        }

        // if the warmup is changed at the console, restart it
        if g.cv.g_warmup.modificationCount != g.level.warmupModificationCount {
            g.level.warmupModificationCount = g.cv.g_warmup.modificationCount;
            g.level.warmupTime = -1;
        }

        // if all players have arrived, start the countdown
        if g.level.warmupTime < 0 {
            if g.level.numPlayingClients == 2 {
                // fudge by -1 to account for extra delays
                g.level.warmupTime =
                    g.level.time.wrapping_add(g.cv.g_warmup.integer.wrapping_sub(1).wrapping_mul(1000));
                trap_SetConfigstring(CS_WARMUP, &*va!(c"%i", g.level.warmupTime));
            }
            return;
        }

        // if the warmup time has counted down, restart
        if g.level.time > g.level.warmupTime {
            g.level.warmupTime = g.level.warmupTime.wrapping_add(10000);
            trap_Cvar_Set(c"g_restarted", c"1");
            trap_SendConsoleCommand(EXEC_APPEND as c_int, c"map_restart 0\n");
            g.level.restarted = qtrue;
            return;
        }
    } else if g.cv.g_gametype.integer != GT_SINGLE_PLAYER && g.level.warmupTime != 0 {
        let mut counts = [0 as c_int; TEAM_NUM_TEAMS as usize];
        let mut notEnough: qboolean = qfalse;

        if g.cv.g_gametype.integer > GT_TEAM {
            counts[TEAM_BLUE as usize] = TeamCount(-1, TEAM_BLUE, g) as c_int;
            counts[TEAM_RED as usize] = TeamCount(-1, TEAM_RED, g) as c_int;

            if counts[TEAM_RED as usize] < 1 || counts[TEAM_BLUE as usize] < 1 {
                notEnough = qtrue;
            }
        } else if g.level.numPlayingClients < 2 {
            notEnough = qtrue;
        }

        if notEnough != 0 {
            if g.level.warmupTime != -1 {
                g.level.warmupTime = -1;
                trap_SetConfigstring(CS_WARMUP, &*va!(c"%i", g.level.warmupTime));
                g_logprintf!(g, c"Warmup:\n");
            }
            return; // still waiting for team members
        }

        if g.level.warmupTime == 0 {
            return;
        }

        // if the warmup is changed at the console, restart it
        if g.cv.g_warmup.modificationCount != g.level.warmupModificationCount {
            g.level.warmupModificationCount = g.cv.g_warmup.modificationCount;
            g.level.warmupTime = -1;
        }

        // if all players have arrived, start the countdown
        if g.level.warmupTime < 0 {
            // fudge by -1 to account for extra delays
            g.level.warmupTime = g.level.time.wrapping_add(g.cv.g_warmup.integer.wrapping_sub(1).wrapping_mul(1000));
            trap_SetConfigstring(CS_WARMUP, &*va!(c"%i", g.level.warmupTime));
            return;
        }

        // if the warmup time has counted down, restart
        if g.level.time > g.level.warmupTime {
            g.level.warmupTime = g.level.warmupTime.wrapping_add(10000);
            trap_Cvar_Set(c"g_restarted", c"1");
            trap_SendConsoleCommand(EXEC_APPEND as c_int, c"map_restart 0\n");
            g.level.restarted = qtrue;
            return;
        }
    }
}

/*
==================
CheckVote
==================
*/
pub fn CheckVote(g: &mut Game) {
    if g.level.voteExecuteTime != 0 && g.level.voteExecuteTime < g.level.time {
        g.level.voteExecuteTime = 0;
        trap_SendConsoleCommand(EXEC_APPEND as c_int, &va!(c"%s\n", g.level.voteString));
    }
    if g.level.voteTime == 0 {
        return;
    }
    if g.level.time.wrapping_sub(g.level.voteTime) >= VOTE_TIME {
        trap_SendServerCommand(-1, c"print \"Vote failed.\n\"");
    } else {
        // ATVI Q3 1.32 Patch #9, WNF
        if g.level.voteYes > g.level.numVotingClients / 2 {
            // execute the command, then remove the vote
            trap_SendServerCommand(-1, c"print \"Vote passed.\n\"");
            g.level.voteExecuteTime = g.level.time.wrapping_add(3000);
        } else if g.level.voteNo >= g.level.numVotingClients / 2 {
            // same behavior as a timeout
            trap_SendServerCommand(-1, c"print \"Vote failed.\n\"");
        } else {
            // still waiting for a majority
            return;
        }
    }
    g.level.voteTime = 0;
    trap_SetConfigstring(CS_VOTE_TIME, c"");
}

/*
==================
PrintTeam
==================
*/
pub fn PrintTeam(team: c_int, message: &CStr, g: &mut Game) {
    let mut i: c_int;

    i = 0;
    while i < g.level.maxclients {
        if g.clients[i as usize].sess.sessionTeam != team {
            i += 1;
            continue;
        }
        trap_SendServerCommand(i, message);
        i += 1;
    }
}

/*
==================
SetLeader
==================
*/
pub fn SetLeader(team: c_int, client: c_int, g: &mut Game) {
    let mut i: c_int;

    if g.clients[client as usize].pers.connected == CON_DISCONNECTED {
        let msg = va!(c"print \"%s is not connected\n\"", g.clients[client as usize].pers.netname);
        PrintTeam(team, &msg, g);
        return;
    }
    if g.clients[client as usize].sess.sessionTeam != team {
        let msg = va!(c"print \"%s is not on the team anymore\n\"", g.clients[client as usize].pers.netname);
        PrintTeam(team, &msg, g);
        return;
    }
    i = 0;
    while i < g.level.maxclients {
        if g.clients[i as usize].sess.sessionTeam != team {
            i += 1;
            continue;
        }
        if g.clients[i as usize].sess.teamLeader != 0 {
            g.clients[i as usize].sess.teamLeader = qfalse;
            ClientUserinfoChanged(i, g);
        }
        i += 1;
    }
    g.clients[client as usize].sess.teamLeader = qtrue;
    ClientUserinfoChanged(client, g);
    let msg = va!(c"print \"%s is the new team leader\n\"", g.clients[client as usize].pers.netname);
    PrintTeam(team, &msg, g);
}

/*
==================
CheckTeamLeader
==================
*/
pub fn CheckTeamLeader(team: c_int, g: &mut Game) {
    let mut i: c_int;

    i = 0;
    while i < g.level.maxclients {
        if g.clients[i as usize].sess.sessionTeam != team {
            i += 1;
            continue;
        }
        if g.clients[i as usize].sess.teamLeader != 0 {
            break;
        }
        i += 1;
    }
    if i >= g.level.maxclients {
        i = 0;
        while i < g.level.maxclients {
            if g.clients[i as usize].sess.sessionTeam != team {
                i += 1;
                continue;
            }
            if g.ents[i as usize].r.svFlags & SVF_BOT == 0 {
                g.clients[i as usize].sess.teamLeader = qtrue;
                break;
            }
            i += 1;
        }
        i = 0;
        while i < g.level.maxclients {
            if g.clients[i as usize].sess.sessionTeam != team {
                i += 1;
                continue;
            }
            g.clients[i as usize].sess.teamLeader = qtrue;
            break;
        }
    }
}

/*
==================
CheckTeamVote
==================
*/
pub fn CheckTeamVote(team: c_int, g: &mut Game) {
    let cs_offset: usize;

    if team == TEAM_RED {
        cs_offset = 0;
    } else if team == TEAM_BLUE {
        cs_offset = 1;
    } else {
        return;
    }

    if g.level.teamVoteTime[cs_offset] == 0 {
        return;
    }
    if g.level.time.wrapping_sub(g.level.teamVoteTime[cs_offset]) >= VOTE_TIME {
        trap_SendServerCommand(-1, c"print \"Team vote failed.\n\"");
    } else {
        if g.level.teamVoteYes[cs_offset] > g.level.numteamVotingClients[cs_offset] / 2 {
            // execute the command, then remove the vote
            trap_SendServerCommand(-1, c"print \"Team vote passed.\n\"");
            //
            if Q_strncmp(c"leader", &cstr(&g.level.teamVoteString[cs_offset]), 6) == 0 {
                //set the team leader
                let leader = atoi(&cstr(&g.level.teamVoteString[cs_offset][7..]));
                SetLeader(team, leader, g);
            } else {
                trap_SendConsoleCommand(EXEC_APPEND as c_int, &va!(c"%s\n", g.level.teamVoteString[cs_offset]));
            }
        } else if g.level.teamVoteNo[cs_offset] >= g.level.numteamVotingClients[cs_offset] / 2 {
            // same behavior as a timeout
            trap_SendServerCommand(-1, c"print \"Team vote failed.\n\"");
        } else {
            // still waiting for a majority
            return;
        }
    }
    g.level.teamVoteTime[cs_offset] = 0;
    trap_SetConfigstring(CS_TEAMVOTE_TIME + cs_offset as c_int, c"");
}

/*
==================
CheckCvars
==================
*/

pub fn CheckCvars(g: &mut Game) {
    if g.cv.g_password.modificationCount != g.lastMod {
        g.lastMod = g.cv.g_password.modificationCount;
        if g.cv.g_password.string[0] != 0 && Q_stricmp(&cstr(&g.cv.g_password.string), c"none") != 0 {
            trap_Cvar_Set(c"g_needpass", c"1");
        } else {
            trap_Cvar_Set(c"g_needpass", c"0");
        }
    }
}

/*
=============
G_RunThink

Runs thinking code for this frame if necessary
=============
*/
pub fn G_RunThink(ent: EntNum, g: &mut Game) {
    let thinktime: f32;

    thinktime = g.ents[ent].nextthink as f32;
    if thinktime <= 0.0 {
        return;
    }
    if thinktime > g.level.time as f32 {
        return;
    }

    g.ents[ent].nextthink = 0;
    if g.ents[ent].think.is_none() {
        g_error!(c"NULL ent->think");
    }
    if let Some(think) = g.ents[ent].think {
        think(ent, g);
    }
}

/*
================
G_RunFrame

Advances the non-player objects in the world
================
*/
pub fn G_RunFrame(levelTime: c_int, g: &mut Game) {
    let mut i: c_int;
    let _msec: c_int;
    let mut _start: c_int;
    let mut _end: c_int;

    // if we are waiting for the level to restart, do nothing
    if g.level.restarted != 0 {
        return;
    }

    g.level.framenum = g.level.framenum.wrapping_add(1);
    g.level.previousTime = g.level.time;
    g.level.time = levelTime;
    _msec = g.level.time.wrapping_sub(g.level.previousTime);

    // get any cvar changes
    G_UpdateCvars(g);

    //
    // go through all allocated objects
    //
    _start = trap_Milliseconds();
    let mut ent: EntNum = 0;
    i = 0;
    while i < g.level.num_entities {
        'next: {
            if g.ents[ent].inuse == 0 {
                break 'next;
            }

            // clear events that are too old
            if g.level.time.wrapping_sub(g.ents[ent].eventTime) > EVENT_VALID_MSEC {
                if g.ents[ent].s.event != 0 {
                    g.ents[ent].s.event = 0; // &= EV_EVENT_BITS;
                    if let Some(client) = g.ents[ent].client.get() {
                        g.clients[client].ps.externalEvent = 0;
                        // predicted events should never be set to zero
                        //ent->client->ps.events[0] = 0;
                        //ent->client->ps.events[1] = 0;
                    }
                }
                if g.ents[ent].freeAfterEvent != 0 {
                    // tempEntities or dropped items completely go away after their event
                    G_FreeEntity(ent, g);
                    break 'next;
                } else if g.ents[ent].unlinkAfterEvent != 0 {
                    // items that will respawn will hide themselves after their pickup event
                    g.ents[ent].unlinkAfterEvent = qfalse;
                    trap_UnlinkEntity(&mut g.ents[ent]);
                }
            }

            // temporary entities don't think
            if g.ents[ent].freeAfterEvent != 0 {
                break 'next;
            }

            if g.ents[ent].r.linked == 0 && g.ents[ent].neverFree != 0 {
                break 'next;
            }

            if g.ents[ent].s.eType == ET_MISSILE {
                G_RunMissile(ent, g);
                break 'next;
            }

            if g.ents[ent].s.eType == ET_ITEM || g.ents[ent].physicsObject != 0 {
                G_RunItem(ent, g);
                break 'next;
            }

            if g.ents[ent].s.eType == ET_MOVER {
                G_RunMover(ent, g);
                break 'next;
            }

            if i < MAX_CLIENTS {
                G_RunClient(ent, g);
                break 'next;
            }

            G_RunThink(ent, g);
        }
        i += 1;
        ent += 1;
    }
    _end = trap_Milliseconds();

    _start = trap_Milliseconds();
    // perform final fixups on the players
    ent = 0;
    i = 0;
    while i < g.level.maxclients {
        if g.ents[ent].inuse != 0 {
            ClientEndFrame(ent, g);
        }
        i += 1;
        ent += 1;
    }
    _end = trap_Milliseconds();

    // see if it is time to do a tournement restart
    CheckTournament(g);

    // see if it is time to end the level
    CheckExitRules(g);

    // update to team status?
    CheckTeamStatus(g);

    // cancel vote if timed out
    CheckVote(g);

    // check team votes
    CheckTeamVote(TEAM_RED, g);
    CheckTeamVote(TEAM_BLUE, g);

    // for tracking changes
    CheckCvars(g);

    if g.cv.g_listEntity.integer != 0 {
        i = 0;
        while i < MAX_GENTITIES {
            g_printf!(c"%4i: %s\n", i, g.ents[i as usize].classname.unwrap_or(c"(null)"));
            i += 1;
        }
        trap_Cvar_Set(c"g_listEntity", c"0");
    }
}
