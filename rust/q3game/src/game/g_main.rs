//! g_main.c: the module's entry point (vmMain), the globals (level,
//! g_entities, g_clients, the cvars and their table), game init and
//! shutdown, the frame (G_RunFrame), ranks and scores, the intermission and
//! level exit rules, warmup and tournament handling, votes, and the
//! printing functions (G_Printf, G_Error, G_LogPrintf, and the Com_Printf
//! and Com_Error that q_shared and bg_* call).
//!
//! The variadic functions are defined with `q3shared::variadic!` in the
//! private module `def`; Rust code calls them through the `extern "C"`
//! declarations in g_local_h.rs.
//!
//! "gamedate" is the C's `__DATE__`: build.rs passes the build date in the
//! same "Mmm dd yyyy" form (SOURCE_DATE_EPOCH, as GCC, when it is set).
//!
//! Found in the C:
//! - G_Printf, G_Error, Com_Printf, Com_Error and G_LogPrintf format with
//!   vsprintf into a 1024-byte buffer, which a longer message overruns.
//!   Here they format with vsnprintf, so a longer message is cut to fit.
//! - CalculateRanks clears level.numteamVotingClients[0..TEAM_NUM_TEAMS],
//!   but the array has 2 entries: the C (GCC -O2, one 16-byte store) also
//!   zeroes the next two fields, level.spawning and level.numSpawnVars.
//!   Here those two are zeroed by name, so the effect is the same.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use std::ffi::{CStr, CString};

extern "C-unwind" {
    fn qsort(
        base: *mut c_void,
        nmemb: usize,
        size: usize,
        compar: Option<unsafe extern "C-unwind" fn(*const c_void, *const c_void) -> c_int>,
    );
}

/// The game module's state: g_main.c's `level` (and, as they move in, the
/// module's other globals), in [`GAME`]. vmMain borrows it and passes it
/// down as `g`; see q3shared::global for the rules. g_entities and
/// g_clients stay outside it ([`G_ENTITIES`], [`G_CLIENTS`]):
/// trap_LocateGameData gives their addresses to the engine, which reads and
/// writes them.
pub struct Game {
    pub level: level_locals_t,
    /// the vmCvar_ts
    pub cv: GameCvars,
    /// gameCvarTable's modificationCounts (for tracking changes)
    pub cvarModificationCounts: [c_int; GAME_CVAR_TABLE_SIZE],
    /// the bots (ai_*.c)
    pub ai: Ai,
    pub allocPoint: c_int,
    /// the IP filters (at most MAX_IPFILTERS)
    pub ipFilters: Vec<ipFilter_t>,
    /// the shader remaps (at most MAX_SHADER_REMAPS)
    pub remappedShaders: Vec<shaderRemap_t>,
    pub BuildShaderStateConfig_buff: [c_char; MAX_STRING_CHARS as usize * 4],
    pub vtos_index: c_int,
    pub vtos_str: [[c_char; 32]; 8],
    /// G_MoverPush's saved positions (pushed[] and pushed_p), as a stack
    pub pushed: Vec<pushed_t>,
    pub teamgame: teamgame_t,
    #[cfg_attr(not(missionpack), allow(dead_code))] // used by MISSIONPACK code only
    pub neutralObelisk: EntIdx,
    /// the bots' info strings (at most MAX_BOTS; in the pool)
    pub g_botInfos: Vec<*mut c_char>,
    /// the arenas' info strings (at most MAX_ARENAS; in the pool)
    pub g_arenaInfos: Vec<*mut c_char>,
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
            level: unsafe { core::mem::zeroed() },
            // SAFETY: vmCvar_ts are integers, a float and a char array
            cv: unsafe { core::mem::zeroed() },
            cvarModificationCounts: [0; GAME_CVAR_TABLE_SIZE],
            ai: Ai::new(),
            allocPoint: 0,
            ipFilters: Vec::new(),
            remappedShaders: Vec::new(),
            BuildShaderStateConfig_buff: [0; MAX_STRING_CHARS as usize * 4],
            vtos_index: 0,
            vtos_str: [[0; 32]; 8],
            pushed: Vec::new(),
            teamgame: unsafe { core::mem::zeroed() },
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
}

pub static GAME: Global<Game> = Global::new(Game::new());

#[repr(C)]
#[derive(Copy, Clone)]
struct cvarTable_t {
    /// the vmCvar_t's offset in GameCvars, if it has one
    vmCvar: Option<usize>,
    cvarName: *const c_char,
    defaultString: *const c_char,
    cvarFlags: c_int,
    trackChange: qboolean, // track this variable, and announce if changed
    teamShader: qboolean,  // track and if changed, update shader state
}

/// g_main.c's `g_entities` and `g_clients`: shared with the engine, which
/// trap_LocateGameData hands their addresses (see q3shared::global::Shared)
pub static G_ENTITIES: Shared<[gentity_t; MAX_GENTITIES as usize]> = Shared::new(unsafe { core::mem::zeroed() });
pub static G_CLIENTS: Shared<[gclient_t; MAX_CLIENTS as usize]> = Shared::new(unsafe { core::mem::zeroed() });

/// `g_entities`: its first entity
#[inline(always)]
pub fn g_entities() -> *mut gentity_t {
    G_ENTITIES.as_ptr().cast()
}

/// `&g_entities[i]`, bounds-checked as the indexing is
#[inline(always)]
pub fn g_entity(i: usize) -> *mut gentity_t {
    // SAFETY: a place in the static, not a reference to it
    unsafe { &raw mut (*G_ENTITIES.as_ptr())[i] }
}

/// `g_clients`: its first client
#[inline(always)]
pub fn g_clients() -> *mut gclient_t {
    G_CLIENTS.as_ptr().cast()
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
            cvarName: c!($name),
            defaultString: $def,
            cvarFlags: $flags,
            trackChange: $track,
            teamShader: $shader,
        }
    };
}

/// The C's `__DATE__` (build.rs)
const GAMEDATE: *const c_char = concat!(env!("Q3GAME_DATE"), "\0").as_ptr() as *const c_char;

#[cfg(not(missionpack))]
const GAME_CVAR_TABLE_SIZE: usize = 46;
#[cfg(missionpack)]
const GAME_CVAR_TABLE_SIZE: usize = 57;

// bk001129 - made static to avoid aliasing
const gameCvarTable: [cvarTable_t; GAME_CVAR_TABLE_SIZE] = [
    // don't override the cheat state set by the system
    cv!(Some(std::mem::offset_of!(GameCvars, g_cheats)), "sv_cheats", c!(""), 0, qfalse),
    // noset vars
    cv!(None, "gamename", GAMEVERSION.as_ptr() as *const c_char, CVAR_SERVERINFO | CVAR_ROM, qfalse),
    cv!(None, "gamedate", GAMEDATE, CVAR_ROM, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_restarted)), "g_restarted", c!("0"), CVAR_ROM, qfalse),
    cv!(None, "sv_mapname", c!(""), CVAR_SERVERINFO | CVAR_ROM, qfalse),
    // latched vars
    cv!(
        Some(std::mem::offset_of!(GameCvars, g_gametype)),
        "g_gametype",
        c!("0"),
        CVAR_SERVERINFO | CVAR_USERINFO | CVAR_LATCH,
        qfalse
    ),
    cv!(
        Some(std::mem::offset_of!(GameCvars, g_maxclients)),
        "sv_maxclients",
        c!("8"),
        CVAR_SERVERINFO | CVAR_LATCH | CVAR_ARCHIVE,
        qfalse
    ),
    cv!(
        Some(std::mem::offset_of!(GameCvars, g_maxGameClients)),
        "g_maxGameClients",
        c!("0"),
        CVAR_SERVERINFO | CVAR_LATCH | CVAR_ARCHIVE,
        qfalse
    ),
    // change anytime vars
    cv!(Some(std::mem::offset_of!(GameCvars, g_dmflags)), "dmflags", c!("0"), CVAR_SERVERINFO | CVAR_ARCHIVE, qtrue),
    cv!(
        Some(std::mem::offset_of!(GameCvars, g_fraglimit)),
        "fraglimit",
        c!("20"),
        CVAR_SERVERINFO | CVAR_ARCHIVE | CVAR_NORESTART,
        qtrue
    ),
    cv!(
        Some(std::mem::offset_of!(GameCvars, g_timelimit)),
        "timelimit",
        c!("0"),
        CVAR_SERVERINFO | CVAR_ARCHIVE | CVAR_NORESTART,
        qtrue
    ),
    cv!(
        Some(std::mem::offset_of!(GameCvars, g_capturelimit)),
        "capturelimit",
        c!("8"),
        CVAR_SERVERINFO | CVAR_ARCHIVE | CVAR_NORESTART,
        qtrue
    ),
    cv!(
        Some(std::mem::offset_of!(GameCvars, g_synchronousClients)),
        "g_synchronousClients",
        c!("0"),
        CVAR_SYSTEMINFO,
        qfalse
    ),
    cv!(Some(std::mem::offset_of!(GameCvars, g_friendlyFire)), "g_friendlyFire", c!("0"), CVAR_ARCHIVE, qtrue),
    cv!(Some(std::mem::offset_of!(GameCvars, g_teamAutoJoin)), "g_teamAutoJoin", c!("0"), CVAR_ARCHIVE, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_teamForceBalance)), "g_teamForceBalance", c!("0"), CVAR_ARCHIVE, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_warmup)), "g_warmup", c!("20"), CVAR_ARCHIVE, qtrue),
    cv!(Some(std::mem::offset_of!(GameCvars, g_doWarmup)), "g_doWarmup", c!("0"), 0, qtrue),
    cv!(Some(std::mem::offset_of!(GameCvars, g_log)), "g_log", c!("games.log"), CVAR_ARCHIVE, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_logSync)), "g_logSync", c!("0"), CVAR_ARCHIVE, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_password)), "g_password", c!(""), CVAR_USERINFO, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_banIPs)), "g_banIPs", c!(""), CVAR_ARCHIVE, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_filterBan)), "g_filterBan", c!("1"), CVAR_ARCHIVE, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_needpass)), "g_needpass", c!("0"), CVAR_SERVERINFO | CVAR_ROM, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_dedicated)), "dedicated", c!("0"), 0, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_speed)), "g_speed", c!("320"), 0, qtrue),
    cv!(Some(std::mem::offset_of!(GameCvars, g_gravity)), "g_gravity", c!("800"), 0, qtrue),
    cv!(Some(std::mem::offset_of!(GameCvars, g_knockback)), "g_knockback", c!("1000"), 0, qtrue),
    cv!(Some(std::mem::offset_of!(GameCvars, g_quadfactor)), "g_quadfactor", c!("3"), 0, qtrue),
    cv!(Some(std::mem::offset_of!(GameCvars, g_weaponRespawn)), "g_weaponrespawn", c!("5"), 0, qtrue),
    cv!(Some(std::mem::offset_of!(GameCvars, g_weaponTeamRespawn)), "g_weaponTeamRespawn", c!("30"), 0, qtrue),
    cv!(Some(std::mem::offset_of!(GameCvars, g_forcerespawn)), "g_forcerespawn", c!("20"), 0, qtrue),
    cv!(Some(std::mem::offset_of!(GameCvars, g_inactivity)), "g_inactivity", c!("0"), 0, qtrue),
    cv!(Some(std::mem::offset_of!(GameCvars, g_debugMove)), "g_debugMove", c!("0"), 0, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_debugDamage)), "g_debugDamage", c!("0"), 0, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_debugAlloc)), "g_debugAlloc", c!("0"), 0, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_motd)), "g_motd", c!(""), 0, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_blood)), "com_blood", c!("1"), 0, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_podiumDist)), "g_podiumDist", c!("80"), 0, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_podiumDrop)), "g_podiumDrop", c!("70"), 0, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_allowVote)), "g_allowVote", c!("1"), CVAR_ARCHIVE, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_listEntity)), "g_listEntity", c!("0"), 0, qfalse),
    #[cfg(missionpack)]
    cv!(Some(std::mem::offset_of!(GameCvars, g_obeliskHealth)), "g_obeliskHealth", c!("2500"), 0, qfalse),
    #[cfg(missionpack)]
    cv!(Some(std::mem::offset_of!(GameCvars, g_obeliskRegenPeriod)), "g_obeliskRegenPeriod", c!("1"), 0, qfalse),
    #[cfg(missionpack)]
    cv!(Some(std::mem::offset_of!(GameCvars, g_obeliskRegenAmount)), "g_obeliskRegenAmount", c!("15"), 0, qfalse),
    #[cfg(missionpack)]
    cv!(
        Some(std::mem::offset_of!(GameCvars, g_obeliskRespawnDelay)),
        "g_obeliskRespawnDelay",
        c!("10"),
        CVAR_SERVERINFO,
        qfalse
    ),
    #[cfg(missionpack)]
    cv!(Some(std::mem::offset_of!(GameCvars, g_cubeTimeout)), "g_cubeTimeout", c!("30"), 0, qfalse),
    #[cfg(missionpack)]
    cv!(
        Some(std::mem::offset_of!(GameCvars, g_redteam)),
        "g_redteam",
        c!("Stroggs"),
        CVAR_ARCHIVE | CVAR_SERVERINFO | CVAR_USERINFO,
        qtrue,
        qtrue
    ),
    #[cfg(missionpack)]
    cv!(
        Some(std::mem::offset_of!(GameCvars, g_blueteam)),
        "g_blueteam",
        c!("Pagans"),
        CVAR_ARCHIVE | CVAR_SERVERINFO | CVAR_USERINFO,
        qtrue,
        qtrue
    ),
    #[cfg(missionpack)]
    cv!(Some(std::mem::offset_of!(GameCvars, g_singlePlayer)), "ui_singlePlayerActive", c!(""), 0, qfalse, qfalse),
    #[cfg(missionpack)]
    cv!(Some(std::mem::offset_of!(GameCvars, g_enableDust)), "g_enableDust", c!("0"), CVAR_SERVERINFO, qtrue, qfalse),
    #[cfg(missionpack)]
    cv!(
        Some(std::mem::offset_of!(GameCvars, g_enableBreath)),
        "g_enableBreath",
        c!("0"),
        CVAR_SERVERINFO,
        qtrue,
        qfalse
    ),
    #[cfg(missionpack)]
    cv!(Some(std::mem::offset_of!(GameCvars, g_proxMineTimeout)), "g_proxMineTimeout", c!("20000"), 0, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_smoothClients)), "g_smoothClients", c!("1"), 0, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, pmove_fixed)), "pmove_fixed", c!("0"), CVAR_SYSTEMINFO, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, pmove_msec)), "pmove_msec", c!("8"), CVAR_SYSTEMINFO, qfalse),
    cv!(Some(std::mem::offset_of!(GameCvars, g_rankings)), "g_rankings", c!("0"), 0, qfalse),
];

/// The vmCvar_t at `offset` in GameCvars (a gameCvarTable entry's)
fn cvar_at(cv: &mut GameCvars, offset: usize) -> &mut vmCvar_t {
    // SAFETY: the table's offsets are offset_of!(GameCvars, a vmCvar_t)
    unsafe { &mut *(cv as *mut GameCvars as *mut u8).add(offset).cast::<vmCvar_t>() }
}

/// `&level.clients[i]`
#[inline(always)]
unsafe fn client_at(i: c_int) -> *mut gclient_t {
    // level.clients is g_clients
    g_clients().offset(i as isize)
}

/// vmMain: the server's calls into the module (q3shared's GameExports).
/// Each is an entry point: the one borrow of the state, passed down. A
/// nested call (trap_DropClient, trap_BotUserCommand) borrows it again
/// while the outer call has lent its `g` to that trap.
struct GameModule;

/// The state, at an entry point
#[inline(always)]
fn game() -> &'static mut Game {
    // SAFETY: see GameModule
    unsafe { GAME.get() }
}

impl GameExports for GameModule {
    fn Init(&self, levelTime: c_int, randomSeed: c_int, restart: bool) {
        unsafe { G_InitGame(levelTime, randomSeed, restart as c_int, game()) }
    }
    fn Shutdown(&self, restart: bool) {
        unsafe { G_ShutdownGame(restart as c_int, game()) }
    }
    fn ClientConnect(&self, clientNum: c_int, firstTime: bool, isBot: bool) -> Option<CString> {
        let r = unsafe { ClientConnect(clientNum, firstTime as qboolean, isBot as qboolean, game()) };
        // SAFETY: ClientConnect returns NULL or a NUL-terminated string
        (!r.is_null()).then(|| unsafe { CStr::from_ptr(r) }.to_owned())
    }
    fn ClientThink(&self, clientNum: c_int) {
        unsafe { ClientThink(clientNum, game()) }
    }
    fn ClientUserinfoChanged(&self, clientNum: c_int) {
        unsafe { ClientUserinfoChanged(clientNum, game()) }
    }
    fn ClientDisconnect(&self, clientNum: c_int) {
        unsafe { ClientDisconnect(clientNum, game()) }
    }
    fn ClientBegin(&self, clientNum: c_int) {
        unsafe { ClientBegin(clientNum, game()) }
    }
    fn ClientCommand(&self, clientNum: c_int) {
        unsafe { ClientCommand(clientNum, game()) }
    }
    fn RunFrame(&self, levelTime: c_int) {
        unsafe { G_RunFrame(levelTime, game()) }
    }
    fn ConsoleCommand(&self) -> bool {
        unsafe { ConsoleCommand(game()) != 0 }
    }
    fn BotAIStartFrame(&self, time: c_int) -> c_int {
        unsafe { BotAIStartFrame(time, game()) }
    }
}

/// How the engine enters the module (q3platform's native_module!)
pub const ENTRY: ModuleEntry = ModuleEntry::Game { set_imports, exports: &GameModule };

// G_Printf, G_Error, Com_Error, Com_Printf and G_LogPrintf (C variadics):
// the calls format at the call site (g_printf! ..., defined in mod.rs) and
// hand the format to these, which format into the C's buffers.

/// G_Printf (g_printf!)
pub unsafe fn G_Printf_fmt(f: Fmt) {
    let mut text = [0 as c_char; 1024];

    f(text.as_mut_ptr(), text.len());

    trap_Printf(cs(text.as_ptr()));
}

/// G_Error (g_error!)
pub unsafe fn G_Error_fmt(f: Fmt) {
    let mut text = [0 as c_char; 1024];

    f(text.as_mut_ptr(), text.len());

    trap_Error(cs(text.as_ptr()));
}

//===================================================================

// #ifndef GAME_HARD_LINKED
// this is only here so the functions in q_shared.c and bg_*.c can link

/// Com_Error (com_error!, the module's): does not return (trap_Error
/// leaves vmMain)
pub unsafe fn Com_Error_fmt(_level: c_int, f: Fmt) -> ! {
    let mut text = [0 as c_char; 1024];

    f(text.as_mut_ptr(), text.len());

    g_error!(c!("%s"), text.as_ptr());
    std::process::abort()
}

/// Com_Printf (com_printf!, the module's)
pub unsafe fn Com_Printf_fmt(f: Fmt) {
    let mut text = [0 as c_char; 1024];

    f(text.as_mut_ptr(), text.len());

    g_printf!(c!("%s"), text.as_ptr());
}

/*
=================
G_LogPrintf

Print to the logfile with a time stamp if it is open
=================
*/
/// G_LogPrintf (g_logprintf!)
pub unsafe fn G_LogPrintf_fmt(f: Fmt, g: &mut Game) {
    // (g_logprintf! formats into a buffer of its own first, so that its
    // arguments may read g)
    let mut string = [0 as c_char; 1024];
    let min: c_int;
    let tens: c_int;
    let mut sec: c_int;

    sec = g.level.time / 1000;

    min = sec / 60;
    sec -= min * 60;
    tens = sec / 10;
    sec -= tens * 10;

    com_sprintf!(string.as_mut_ptr(), string.len() as c_int, c!("%3i:%i%i "), min, tens, sec);

    f(string.as_mut_ptr().add(7), string.len() - 7);

    if g.cv.g_dedicated.integer != 0 {
        g_printf!(c!("%s"), string.as_ptr().add(7));
    }

    if g.level.logFile == 0 {
        return;
    }

    trap_FS_Write(&string[..strlen(string.as_ptr())], g.level.logFile);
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
pub unsafe fn G_FindTeams(g: &mut Game) {
    let mut e: *mut gentity_t;
    let mut e2: *mut gentity_t;
    let mut i: c_int;
    let mut j: c_int;
    let mut c: c_int;
    let mut c2: c_int;

    c = 0;
    c2 = 0;
    i = 1;
    e = g_ent(i);
    while i < g.level.num_entities {
        'next: {
            if (*e).inuse == 0 {
                break 'next;
            }
            if (*e).team.is_null() {
                break 'next;
            }
            if (*e).flags & FL_TEAMSLAVE != 0 {
                break 'next;
            }
            (*e).teammaster = EntIdx::of(e);
            c += 1;
            c2 += 1;
            j = i + 1;
            e2 = e.add(1);
            while j < g.level.num_entities {
                'next2: {
                    if (*e2).inuse == 0 {
                        break 'next2;
                    }
                    if (*e2).team.is_null() {
                        break 'next2;
                    }
                    if (*e2).flags & FL_TEAMSLAVE != 0 {
                        break 'next2;
                    }
                    if strcmp((*e).team, (*e2).team) == 0 {
                        c2 += 1;
                        (*e2).teamchain = (*e).teamchain;
                        (*e).teamchain = EntIdx::of(e2);
                        (*e2).teammaster = EntIdx::of(e);
                        (*e2).flags |= FL_TEAMSLAVE;

                        // make sure that targets only point at the master
                        if !(*e2).targetname.is_null() {
                            (*e).targetname = (*e2).targetname;
                            (*e2).targetname = null_mut();
                        }
                    }
                }
                j += 1;
                e2 = e2.add(1);
            }
        }
        i += 1;
        e = e.add(1);
    }

    g_printf!(c!("%i teams with %i entities\n"), c, c2);
}

#[cfg_attr(not(missionpack), allow(unused_variables))]
pub unsafe fn G_RemapTeamShaders(g: &mut Game) {
    #[cfg(missionpack)]
    {
        let mut string = [0 as c_char; 1024];
        let f: f32 = g.level.time as f32 * 0.001;
        com_sprintf!(
            string.as_mut_ptr(),
            string.len() as c_int,
            c!("team_icon/%s_red"),
            g.cv.g_redteam.string.as_ptr()
        );
        AddRemap(c!("textures/ctf2/redteam01"), string.as_ptr(), f, g);
        AddRemap(c!("textures/ctf2/redteam02"), string.as_ptr(), f, g);
        com_sprintf!(
            string.as_mut_ptr(),
            string.len() as c_int,
            c!("team_icon/%s_blue"),
            g.cv.g_blueteam.string.as_ptr()
        );
        AddRemap(c!("textures/ctf2/blueteam01"), string.as_ptr(), f, g);
        AddRemap(c!("textures/ctf2/blueteam02"), string.as_ptr(), f, g);
        trap_SetConfigstring(CS_SHADERSTATE, cs(BuildShaderStateConfig(g)));
    }
}

/*
=================
G_RegisterCvars
=================
*/
pub unsafe fn G_RegisterCvars(g: &mut Game) {
    let mut remapped: qboolean = qfalse;

    for (i, cv) in gameCvarTable.iter().enumerate() {
        let vmCvar = cv.vmCvar.map(|o| cvar_at(&mut g.cv, o));
        trap_Cvar_Register(vmCvar, cs(cv.cvarName), cs(cv.defaultString), cv.cvarFlags);
        if let Some(o) = cv.vmCvar {
            g.cvarModificationCounts[i] = cvar_at(&mut g.cv, o).modificationCount;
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
        g_printf!(c!("g_gametype %i is out of range, defaulting to 0\n"), g.cv.g_gametype.integer);
        trap_Cvar_Set(c"g_gametype", c"0");
    }

    g.level.warmupModificationCount = g.cv.g_warmup.modificationCount;
}

/*
=================
G_UpdateCvars
=================
*/
pub unsafe fn G_UpdateCvars(g: &mut Game) {
    let mut remapped: qboolean = qfalse;

    for (i, cv) in gameCvarTable.iter().enumerate() {
        if let Some(o) = cv.vmCvar {
            let vmCvar = cvar_at(&mut g.cv, o);
            trap_Cvar_Update(vmCvar);

            if g.cvarModificationCounts[i] != vmCvar.modificationCount {
                g.cvarModificationCounts[i] = vmCvar.modificationCount;

                if cv.trackChange != 0 {
                    trap_SendServerCommand(
                        -1,
                        cs(va!(c!("print \"Server: %s changed to %s\n\""), cv.cvarName, vmCvar.string.as_ptr())),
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
pub unsafe fn G_InitGame(levelTime: c_int, randomSeed: c_int, restart: c_int, g: &mut Game) {
    let mut i: c_int;

    g_printf!(c!("------- Game Initialization -------\n"));
    g_printf!(c!("gamename: %s\n"), GAMEVERSION.as_ptr() as *const c_char);
    g_printf!(c!("gamedate: %s\n"), GAMEDATE);

    srand(randomSeed as u32);

    G_RegisterCvars(g);

    G_ProcessIPBans(g);

    G_InitMemory(g);

    // set some level globals
    memset(addr_of_mut!(g.level) as *mut c_void, 0, size_of::<level_locals_t>());
    g.level.time = levelTime;
    g.level.startTime = levelTime;

    g.level.snd_fry = G_SoundIndex(c!("sound/player/fry.wav") as *mut c_char); // FIXME standing in lava / slime

    if g.cv.g_gametype.integer != GT_SINGLE_PLAYER && g.cv.g_log.string[0] != 0 {
        if g.cv.g_logSync.integer != 0 {
            trap_FS_FOpenFile(cs(g.cv.g_log.string.as_ptr()), &mut g.level.logFile, FS_APPEND_SYNC);
        } else {
            trap_FS_FOpenFile(cs(g.cv.g_log.string.as_ptr()), &mut g.level.logFile, FS_APPEND);
        }
        if g.level.logFile == 0 {
            g_printf!(c!("WARNING: Couldn't open logfile: %s\n"), g.cv.g_log.string.as_ptr());
        } else {
            let mut serverinfo = [0 as c_char; MAX_INFO_STRING as usize];

            trap_GetServerinfo(&mut serverinfo);

            g_logprintf!(g, c!("------------------------------------------------------------\n"));
            g_logprintf!(g, c!("InitGame: %s\n"), serverinfo.as_ptr());
        }
    } else {
        g_printf!(c!("Not logging to disk.\n"));
    }

    G_InitWorldSession(g);

    // initialize all entities for this game
    memset(g_entities() as *mut c_void, 0, MAX_GENTITIES as usize * size_of::<gentity_t>());
    g.level.gentities = g_entities();

    // initialize all clients for this game
    g.level.maxclients = g.cv.g_maxclients.integer;
    memset(g_clients() as *mut c_void, 0, MAX_CLIENTS as usize * size_of::<gclient_t>());
    g.level.clients = g_clients();

    // set client fields on player ents
    i = 0;
    while i < g.level.maxclients {
        (*g_entity(i as usize)).client = g.level.clients.offset(i as isize);
        i += 1;
    }

    // always leave room for the max number of clients,
    // even if they aren't all used, so numbers inside that
    // range are NEVER anything but clients
    g.level.num_entities = MAX_CLIENTS;

    // let the server system know where the entites are
    trap_LocateGameData(
        g.level.gentities,
        g.level.num_entities,
        size_of::<gentity_t>() as c_int,
        addr_of_mut!((*g.level.clients).ps),
        size_of::<gclient_t>() as c_int,
    );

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

    g_printf!(c!("-----------------------------------\n"));

    if g.cv.g_gametype.integer == GT_SINGLE_PLAYER || trap_Cvar_VariableIntegerValue(c"com_buildScript") != 0 {
        G_ModelIndex(SP_PODIUM_MODEL.as_ptr() as *mut c_char);
        G_SoundIndex(c!("sound/player/gurp1.wav") as *mut c_char);
        G_SoundIndex(c!("sound/player/gurp2.wav") as *mut c_char);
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
pub unsafe fn G_ShutdownGame(restart: c_int, g: &mut Game) {
    g_printf!(c!("==== ShutdownGame ====\n"));

    if g.level.logFile != 0 {
        g_logprintf!(g, c!("ShutdownGame:\n"));
        g_logprintf!(g, c!("------------------------------------------------------------\n"));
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
pub unsafe fn AddTournamentPlayer(g: &mut Game) {
    let mut i: c_int;
    let mut client: *mut gclient_t;
    let mut nextInLine: *mut gclient_t;

    if g.level.numPlayingClients >= 2 {
        return;
    }

    // never change during intermission
    if g.level.intermissiontime != 0 {
        return;
    }

    nextInLine = null_mut();

    i = 0;
    while i < g.level.maxclients {
        client = client_at(i);
        i += 1;
        if (*client).pers.connected != CON_CONNECTED {
            continue;
        }
        if (*client).sess.sessionTeam != TEAM_SPECTATOR {
            continue;
        }
        // never select the dedicated follow or scoreboard clients
        if (*client).sess.spectatorState == SPECTATOR_SCOREBOARD || (*client).sess.spectatorClient < 0 {
            continue;
        }

        if nextInLine.is_null() || (*client).sess.spectatorTime < (*nextInLine).sess.spectatorTime {
            nextInLine = client;
        }
    }

    if nextInLine.is_null() {
        return;
    }

    g.level.warmupTime = -1;

    // set them to free-for-all team
    SetTeam(g_ent(nextInLine.offset_from(g.level.clients) as c_int), c!("f") as *mut c_char, g);
}

/*
=======================
RemoveTournamentLoser

Make the loser a spectator at the back of the line
=======================
*/
pub unsafe fn RemoveTournamentLoser(g: &mut Game) {
    let clientNum: c_int;

    if g.level.numPlayingClients != 2 {
        return;
    }

    clientNum = g.level.sortedClients[1];

    if (*client_at(clientNum)).pers.connected != CON_CONNECTED {
        return;
    }

    // make them a spectator
    SetTeam(g_ent(clientNum), c!("s") as *mut c_char, g);
}

/*
=======================
AdjustTournamentScores
=======================
*/
pub unsafe fn AdjustTournamentScores(g: &mut Game) {
    let mut clientNum: c_int;

    clientNum = g.level.sortedClients[0];
    if (*client_at(clientNum)).pers.connected == CON_CONNECTED {
        (*client_at(clientNum)).sess.wins = (*client_at(clientNum)).sess.wins.wrapping_add(1);
        ClientUserinfoChanged(clientNum, g);
    }

    clientNum = g.level.sortedClients[1];
    if (*client_at(clientNum)).pers.connected == CON_CONNECTED {
        (*client_at(clientNum)).sess.losses = (*client_at(clientNum)).sess.losses.wrapping_add(1);
        ClientUserinfoChanged(clientNum, g);
    }
}

/*
=============
SortRanks

=============
*/
pub unsafe extern "C-unwind" fn SortRanks(a: *const c_void, b: *const c_void) -> c_int {
    let ca: *mut gclient_t;
    let cb: *mut gclient_t;

    ca = client_at(*(a as *const c_int));
    cb = client_at(*(b as *const c_int));

    // sort special clients last
    if (*ca).sess.spectatorState == SPECTATOR_SCOREBOARD || (*ca).sess.spectatorClient < 0 {
        return 1;
    }
    if (*cb).sess.spectatorState == SPECTATOR_SCOREBOARD || (*cb).sess.spectatorClient < 0 {
        return -1;
    }

    // then connecting clients
    if (*ca).pers.connected == CON_CONNECTING {
        return 1;
    }
    if (*cb).pers.connected == CON_CONNECTING {
        return -1;
    }

    // then spectators
    if (*ca).sess.sessionTeam == TEAM_SPECTATOR && (*cb).sess.sessionTeam == TEAM_SPECTATOR {
        if (*ca).sess.spectatorTime < (*cb).sess.spectatorTime {
            return -1;
        }
        if (*ca).sess.spectatorTime > (*cb).sess.spectatorTime {
            return 1;
        }
        return 0;
    }
    if (*ca).sess.sessionTeam == TEAM_SPECTATOR {
        return 1;
    }
    if (*cb).sess.sessionTeam == TEAM_SPECTATOR {
        return -1;
    }

    // then sort by score
    if (*ca).ps.persistant[PERS_SCORE as usize] > (*cb).ps.persistant[PERS_SCORE as usize] {
        return -1;
    }
    if (*ca).ps.persistant[PERS_SCORE as usize] < (*cb).ps.persistant[PERS_SCORE as usize] {
        return 1;
    }
    0
}

/*
============
CalculateRanks

Recalculates the score ranks of all players
This will be called on every client connect, begin, disconnect, death,
and team change.
============
*/
pub unsafe fn CalculateRanks(g: &mut Game) {
    let mut i: c_int;
    let mut rank: c_int;
    let mut score: c_int;
    let mut newScore: c_int;
    let mut cl: *mut gclient_t;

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
        if (*client_at(i)).pers.connected != CON_DISCONNECTED {
            g.level.sortedClients[g.level.numConnectedClients as usize] = i;
            g.level.numConnectedClients += 1;

            if (*client_at(i)).sess.sessionTeam != TEAM_SPECTATOR {
                g.level.numNonSpectatorClients += 1;

                // decide if this should be auto-followed
                if (*client_at(i)).pers.connected == CON_CONNECTED {
                    g.level.numPlayingClients += 1;
                    if (*g_entity(i as usize)).r.svFlags & SVF_BOT == 0 {
                        g.level.numVotingClients += 1;
                        if (*client_at(i)).sess.sessionTeam == TEAM_RED {
                            g.level.numteamVotingClients[0] += 1;
                        } else if (*client_at(i)).sess.sessionTeam == TEAM_BLUE {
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

    qsort(
        g.level.sortedClients.as_mut_ptr() as *mut c_void,
        g.level.numConnectedClients as usize,
        size_of::<c_int>(),
        Some(SortRanks),
    );

    // set the rank value for all clients that are connected and not spectators
    if g.cv.g_gametype.integer >= GT_TEAM {
        // in team games, rank is just the order of the teams, 0=red, 1=blue, 2=tied
        i = 0;
        while i < g.level.numConnectedClients {
            cl = client_at(g.level.sortedClients[i as usize]);
            if g.level.teamScores[TEAM_RED as usize] == g.level.teamScores[TEAM_BLUE as usize] {
                (*cl).ps.persistant[PERS_RANK as usize] = 2;
            } else if g.level.teamScores[TEAM_RED as usize] > g.level.teamScores[TEAM_BLUE as usize] {
                (*cl).ps.persistant[PERS_RANK as usize] = 0;
            } else {
                (*cl).ps.persistant[PERS_RANK as usize] = 1;
            }
            i += 1;
        }
    } else {
        rank = -1;
        score = 0;
        i = 0;
        while i < g.level.numPlayingClients {
            cl = client_at(g.level.sortedClients[i as usize]);
            newScore = (*cl).ps.persistant[PERS_SCORE as usize];
            if i == 0 || newScore != score {
                rank = i;
                // assume we aren't tied until the next client is checked
                (*client_at(g.level.sortedClients[i as usize])).ps.persistant[PERS_RANK as usize] = rank;
            } else {
                // we are tied with the previous client
                (*client_at(g.level.sortedClients[(i - 1) as usize])).ps.persistant[PERS_RANK as usize] =
                    rank | RANK_TIED_FLAG;
                (*client_at(g.level.sortedClients[i as usize])).ps.persistant[PERS_RANK as usize] =
                    rank | RANK_TIED_FLAG;
            }
            score = newScore;
            if g.cv.g_gametype.integer == GT_SINGLE_PLAYER && g.level.numPlayingClients == 1 {
                (*client_at(g.level.sortedClients[i as usize])).ps.persistant[PERS_RANK as usize] =
                    rank | RANK_TIED_FLAG;
            }
            i += 1;
        }
    }

    // set the CS_SCORES1/2 configstrings, which will be visible to everyone
    if g.cv.g_gametype.integer >= GT_TEAM {
        trap_SetConfigstring(CS_SCORES1, cs(va!(c!("%i"), g.level.teamScores[TEAM_RED as usize])));
        trap_SetConfigstring(CS_SCORES2, cs(va!(c!("%i"), g.level.teamScores[TEAM_BLUE as usize])));
    } else if g.level.numConnectedClients == 0 {
        trap_SetConfigstring(CS_SCORES1, cs(va!(c!("%i"), SCORE_NOT_PRESENT)));
        trap_SetConfigstring(CS_SCORES2, cs(va!(c!("%i"), SCORE_NOT_PRESENT)));
    } else if g.level.numConnectedClients == 1 {
        trap_SetConfigstring(
            CS_SCORES1,
            cs(va!(c!("%i"), (*client_at(g.level.sortedClients[0])).ps.persistant[PERS_SCORE as usize])),
        );
        trap_SetConfigstring(CS_SCORES2, cs(va!(c!("%i"), SCORE_NOT_PRESENT)));
    } else {
        trap_SetConfigstring(
            CS_SCORES1,
            cs(va!(c!("%i"), (*client_at(g.level.sortedClients[0])).ps.persistant[PERS_SCORE as usize])),
        );
        trap_SetConfigstring(
            CS_SCORES2,
            cs(va!(c!("%i"), (*client_at(g.level.sortedClients[1])).ps.persistant[PERS_SCORE as usize])),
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
pub unsafe fn SendScoreboardMessageToAllClients(g: &mut Game) {
    let mut i: c_int;

    i = 0;
    while i < g.level.maxclients {
        if (*client_at(i)).pers.connected == CON_CONNECTED {
            DeathmatchScoreboardMessage(g_ent(i), g);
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
pub unsafe fn MoveClientToIntermission(ent: *mut gentity_t, g: &mut Game) {
    let client = (*ent).client;
    // take out of follow mode if needed
    if (*client).sess.spectatorState == SPECTATOR_FOLLOW {
        StopFollowing(ent);
    }

    // move to the spot
    VectorCopy(g.level.intermission_origin.as_ptr(), (*ent).s.origin.as_mut_ptr());
    VectorCopy(g.level.intermission_origin.as_ptr(), (*client).ps.origin.as_mut_ptr());
    VectorCopy(g.level.intermission_angle.as_ptr(), (*client).ps.viewangles.as_mut_ptr());
    (*client).ps.pm_type = PM_INTERMISSION;

    // clean up powerup info
    memset((*client).ps.powerups.as_mut_ptr() as *mut c_void, 0, size_of_val(&(*client).ps.powerups));

    (*client).ps.eFlags = 0;
    (*ent).s.eFlags = 0;
    (*ent).s.eType = ET_GENERAL;
    (*ent).s.modelindex = 0;
    (*ent).s.loopSound = 0;
    (*ent).s.event = 0;
    (*ent).r.contents = 0;
}

/*
==================
FindIntermissionPoint

This is also used for spectator spawns
==================
*/
pub unsafe fn FindIntermissionPoint(g: &mut Game) {
    let ent: *mut gentity_t;
    let target: *mut gentity_t;
    let mut dir: vec3_t = [0.0; 3];

    // find the intermission spot
    ent = G_Find(null_mut(), FOFS_classname(), c!("info_player_intermission"), g);
    if ent.is_null() {
        // the map creator forgot to put in an intermission point...
        SelectSpawnPoint(
            vec3_origin.as_ptr().cast_mut(),
            g.level.intermission_origin.as_mut_ptr(),
            g.level.intermission_angle.as_mut_ptr(),
            g,
        );
    } else {
        VectorCopy((*ent).s.origin.as_ptr(), g.level.intermission_origin.as_mut_ptr());
        VectorCopy((*ent).s.angles.as_ptr(), g.level.intermission_angle.as_mut_ptr());
        // if it has a target, look towards it
        if !(*ent).target.is_null() {
            target = G_PickTarget((*ent).target, g);
            if !target.is_null() {
                VectorSubtract((*target).s.origin.as_ptr(), g.level.intermission_origin.as_ptr(), dir.as_mut_ptr());
                vectoangles(dir.as_ptr(), g.level.intermission_angle.as_mut_ptr());
            }
        }
    }
}

/// `FOFS(classname)`
#[inline(always)]
fn FOFS_classname() -> c_int {
    core::mem::offset_of!(gentity_t, classname) as c_int
}

/*
==================
BeginIntermission
==================
*/
pub unsafe fn BeginIntermission(g: &mut Game) {
    let mut i: c_int;
    let mut client: *mut gentity_t;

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
        client = g_ent(i);
        i += 1;
        if (*client).inuse == 0 {
            continue;
        }
        // respawn if dead
        if (*client).health <= 0 {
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
pub unsafe fn ExitLevel(g: &mut Game) {
    let mut i: c_int;
    let mut cl: *mut gclient_t;

    //bot interbreeding
    BotInterbreedEndMatch(g);

    // if we are running a tournement map, kick the loser to spectator status,
    // which will automatically grab the next spectator and restart
    if g.cv.g_gametype.integer == GT_TOURNAMENT {
        if g.level.restarted == 0 {
            RemoveTournamentLoser(g);
            trap_SendConsoleCommand(EXEC_APPEND as c_int, c"map_restart 0\n");
            g.level.restarted = qtrue;
            g.level.changemap = null_mut();
            g.level.intermissiontime = 0;
        }
        return;
    }

    trap_SendConsoleCommand(EXEC_APPEND as c_int, c"vstr nextmap\n");
    g.level.changemap = null_mut();
    g.level.intermissiontime = 0;

    // reset all the scores so we don't enter the intermission again
    g.level.teamScores[TEAM_RED as usize] = 0;
    g.level.teamScores[TEAM_BLUE as usize] = 0;
    i = 0;
    while i < g.cv.g_maxclients.integer {
        cl = client_at(i);
        i += 1;
        if (*cl).pers.connected != CON_CONNECTED {
            continue;
        }
        (*cl).ps.persistant[PERS_SCORE as usize] = 0;
    }

    // we need to do this here before chaning to CON_CONNECTING
    G_WriteSessionData(g);

    // change all client states to connecting, so the early players into the
    // next level will know the others aren't done reconnecting
    i = 0;
    while i < g.cv.g_maxclients.integer {
        if (*client_at(i)).pers.connected == CON_CONNECTED {
            (*client_at(i)).pers.connected = CON_CONNECTING;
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
pub unsafe fn LogExit(string: *const c_char, g: &mut Game) {
    let mut i: c_int;
    let mut numSorted: c_int;
    let mut cl: *mut gclient_t;
    #[cfg(missionpack)] // bk001205
    let mut won: qboolean = qtrue;
    g_logprintf!(g, c!("Exit: %s\n"), string);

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
            c!("red:%i  blue:%i\n"),
            g.level.teamScores[TEAM_RED as usize],
            g.level.teamScores[TEAM_BLUE as usize],
        );
    }

    i = 0;
    while i < numSorted {
        let ping: c_int;

        cl = client_at(g.level.sortedClients[i as usize]);
        i += 1;

        if (*cl).sess.sessionTeam == TEAM_SPECTATOR {
            continue;
        }
        if (*cl).pers.connected == CON_CONNECTING {
            continue;
        }

        ping = if (*cl).ps.ping < 999 { (*cl).ps.ping } else { 999 };

        g_logprintf!(
            g,
            c!("score: %i  ping: %i  client: %i %s\n"),
            (*cl).ps.persistant[PERS_SCORE as usize],
            ping,
            g.level.sortedClients[(i - 1) as usize],
            (*cl).pers.netname.as_ptr(),
        );
        #[cfg(missionpack)]
        {
            if g.cv.g_singlePlayer.integer != 0 && g.cv.g_gametype.integer == GT_TOURNAMENT {
                if (*g_entity(cl.offset_from(g.level.clients) as usize)).r.svFlags & SVF_BOT != 0
                    && (*cl).ps.persistant[PERS_RANK as usize] == 0
                {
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
            trap_SendConsoleCommand(EXEC_APPEND as c_int, cs(if won != 0 { c!("spWin\n") } else { c!("spLose\n") }));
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
pub unsafe fn CheckIntermissionExit(g: &mut Game) {
    let mut ready: c_int;
    let mut notReady: c_int;
    let mut i: c_int;
    let mut cl: *mut gclient_t;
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
        cl = client_at(i);
        'next: {
            if (*cl).pers.connected != CON_CONNECTED {
                break 'next;
            }
            if (*g_entity((*cl).ps.clientNum as usize)).r.svFlags & SVF_BOT != 0 {
                break 'next;
            }

            if (*cl).readyToExit != 0 {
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
        cl = client_at(i);
        i += 1;
        if (*cl).pers.connected != CON_CONNECTED {
            continue;
        }
        (*cl).ps.stats[STAT_CLIENTS_READY as usize] = readyMask;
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
pub unsafe fn ScoreIsTied(g: &mut Game) -> qboolean {
    let a: c_int;
    let b: c_int;

    if g.level.numPlayingClients < 2 {
        return qfalse;
    }

    if g.cv.g_gametype.integer >= GT_TEAM {
        return (g.level.teamScores[TEAM_RED as usize] == g.level.teamScores[TEAM_BLUE as usize]) as qboolean;
    }

    a = (*client_at(g.level.sortedClients[0])).ps.persistant[PERS_SCORE as usize];
    b = (*client_at(g.level.sortedClients[1])).ps.persistant[PERS_SCORE as usize];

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
pub unsafe fn CheckExitRules(g: &mut Game) {
    let mut i: c_int;
    let mut cl: *mut gclient_t;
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
            LogExit(c!("Timelimit hit."), g);
            return;
        }
    }

    if g.level.numPlayingClients < 2 {
        return;
    }

    if g.cv.g_gametype.integer < GT_CTF && g.cv.g_fraglimit.integer != 0 {
        if g.level.teamScores[TEAM_RED as usize] >= g.cv.g_fraglimit.integer {
            trap_SendServerCommand(-1, c"print \"Red hit the fraglimit.\n\"");
            LogExit(c!("Fraglimit hit."), g);
            return;
        }

        if g.level.teamScores[TEAM_BLUE as usize] >= g.cv.g_fraglimit.integer {
            trap_SendServerCommand(-1, c"print \"Blue hit the fraglimit.\n\"");
            LogExit(c!("Fraglimit hit."), g);
            return;
        }

        i = 0;
        while i < g.cv.g_maxclients.integer {
            cl = client_at(i);
            i += 1;
            if (*cl).pers.connected != CON_CONNECTED {
                continue;
            }
            if (*cl).sess.sessionTeam != TEAM_FREE {
                continue;
            }

            if (*cl).ps.persistant[PERS_SCORE as usize] >= g.cv.g_fraglimit.integer {
                LogExit(c!("Fraglimit hit."), g);
                trap_SendServerCommand(
                    -1,
                    cs(va!(c!("print \"%s^7 hit the fraglimit.\n\""), (*cl).pers.netname.as_ptr())),
                );
                return;
            }
        }
    }

    if g.cv.g_gametype.integer >= GT_CTF && g.cv.g_capturelimit.integer != 0 {
        if g.level.teamScores[TEAM_RED as usize] >= g.cv.g_capturelimit.integer {
            trap_SendServerCommand(-1, c"print \"Red hit the capturelimit.\n\"");
            LogExit(c!("Capturelimit hit."), g);
            return;
        }

        if g.level.teamScores[TEAM_BLUE as usize] >= g.cv.g_capturelimit.integer {
            trap_SendServerCommand(-1, c"print \"Blue hit the capturelimit.\n\"");
            LogExit(c!("Capturelimit hit."), g);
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
pub unsafe fn CheckTournament(g: &mut Game) {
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
                trap_SetConfigstring(CS_WARMUP, cs(va!(c!("%i"), g.level.warmupTime)));
                g_logprintf!(g, c!("Warmup:\n"));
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
                trap_SetConfigstring(CS_WARMUP, cs(va!(c!("%i"), g.level.warmupTime)));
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
                trap_SetConfigstring(CS_WARMUP, cs(va!(c!("%i"), g.level.warmupTime)));
                g_logprintf!(g, c!("Warmup:\n"));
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
            trap_SetConfigstring(CS_WARMUP, cs(va!(c!("%i"), g.level.warmupTime)));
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
pub unsafe fn CheckVote(g: &mut Game) {
    if g.level.voteExecuteTime != 0 && g.level.voteExecuteTime < g.level.time {
        g.level.voteExecuteTime = 0;
        trap_SendConsoleCommand(EXEC_APPEND as c_int, cs(va!(c!("%s\n"), g.level.voteString.as_ptr())));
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
pub unsafe fn PrintTeam(team: c_int, message: *mut c_char, g: &mut Game) {
    let mut i: c_int;

    i = 0;
    while i < g.level.maxclients {
        if (*client_at(i)).sess.sessionTeam != team {
            i += 1;
            continue;
        }
        trap_SendServerCommand(i, cs(message));
        i += 1;
    }
}

/*
==================
SetLeader
==================
*/
pub unsafe fn SetLeader(team: c_int, client: c_int, g: &mut Game) {
    let mut i: c_int;

    if (*client_at(client)).pers.connected == CON_DISCONNECTED {
        PrintTeam(team, va!(c!("print \"%s is not connected\n\""), (*client_at(client)).pers.netname.as_ptr()), g);
        return;
    }
    if (*client_at(client)).sess.sessionTeam != team {
        PrintTeam(
            team,
            va!(c!("print \"%s is not on the team anymore\n\""), (*client_at(client)).pers.netname.as_ptr()),
            g,
        );
        return;
    }
    i = 0;
    while i < g.level.maxclients {
        if (*client_at(i)).sess.sessionTeam != team {
            i += 1;
            continue;
        }
        if (*client_at(i)).sess.teamLeader != 0 {
            (*client_at(i)).sess.teamLeader = qfalse;
            ClientUserinfoChanged(i, g);
        }
        i += 1;
    }
    (*client_at(client)).sess.teamLeader = qtrue;
    ClientUserinfoChanged(client, g);
    PrintTeam(team, va!(c!("print \"%s is the new team leader\n\""), (*client_at(client)).pers.netname.as_ptr()), g);
}

/*
==================
CheckTeamLeader
==================
*/
pub unsafe fn CheckTeamLeader(team: c_int, g: &mut Game) {
    let mut i: c_int;

    i = 0;
    while i < g.level.maxclients {
        if (*client_at(i)).sess.sessionTeam != team {
            i += 1;
            continue;
        }
        if (*client_at(i)).sess.teamLeader != 0 {
            break;
        }
        i += 1;
    }
    if i >= g.level.maxclients {
        i = 0;
        while i < g.level.maxclients {
            if (*client_at(i)).sess.sessionTeam != team {
                i += 1;
                continue;
            }
            if (*g_entity(i as usize)).r.svFlags & SVF_BOT == 0 {
                (*client_at(i)).sess.teamLeader = qtrue;
                break;
            }
            i += 1;
        }
        i = 0;
        while i < g.level.maxclients {
            if (*client_at(i)).sess.sessionTeam != team {
                i += 1;
                continue;
            }
            (*client_at(i)).sess.teamLeader = qtrue;
            break;
        }
    }
}

/*
==================
CheckTeamVote
==================
*/
pub unsafe fn CheckTeamVote(team: c_int, g: &mut Game) {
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
            if Q_strncmp(c!("leader"), g.level.teamVoteString[cs_offset].as_ptr(), 6) == 0 {
                //set the team leader
                SetLeader(team, atoi(g.level.teamVoteString[cs_offset].as_ptr().add(7)), g);
            } else {
                trap_SendConsoleCommand(
                    EXEC_APPEND as c_int,
                    cs(va!(c!("%s\n"), g.level.teamVoteString[cs_offset].as_ptr())),
                );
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

pub unsafe fn CheckCvars(g: &mut Game) {
    if g.cv.g_password.modificationCount != g.lastMod {
        g.lastMod = g.cv.g_password.modificationCount;
        if g.cv.g_password.string[0] != 0 && Q_stricmp(g.cv.g_password.string.as_ptr(), c!("none")) != 0 {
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
pub unsafe fn G_RunThink(ent: *mut gentity_t, g: &mut Game) {
    let thinktime: f32;

    thinktime = (*ent).nextthink as f32;
    if thinktime <= 0.0 {
        return;
    }
    if thinktime > g.level.time as f32 {
        return;
    }

    (*ent).nextthink = 0;
    if (*ent).think.is_none() {
        g_error!(c!("NULL ent->think"));
    }
    if let Some(think) = (*ent).think {
        think(ent, g);
    }
}

/*
================
G_RunFrame

Advances the non-player objects in the world
================
*/
pub unsafe fn G_RunFrame(levelTime: c_int, g: &mut Game) {
    let mut i: c_int;
    let mut ent: *mut gentity_t;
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
    ent = g_ent(0);
    i = 0;
    while i < g.level.num_entities {
        'next: {
            if (*ent).inuse == 0 {
                break 'next;
            }

            // clear events that are too old
            if g.level.time.wrapping_sub((*ent).eventTime) > EVENT_VALID_MSEC {
                if (*ent).s.event != 0 {
                    (*ent).s.event = 0; // &= EV_EVENT_BITS;
                    if !(*ent).client.is_null() {
                        (*(*ent).client).ps.externalEvent = 0;
                        // predicted events should never be set to zero
                        //ent->client->ps.events[0] = 0;
                        //ent->client->ps.events[1] = 0;
                    }
                }
                if (*ent).freeAfterEvent != 0 {
                    // tempEntities or dropped items completely go away after their event
                    G_FreeEntity(ent, g);
                    break 'next;
                } else if (*ent).unlinkAfterEvent != 0 {
                    // items that will respawn will hide themselves after their pickup event
                    (*ent).unlinkAfterEvent = qfalse;
                    trap_UnlinkEntity(&mut *ent);
                }
            }

            // temporary entities don't think
            if (*ent).freeAfterEvent != 0 {
                break 'next;
            }

            if (*ent).r.linked == 0 && (*ent).neverFree != 0 {
                break 'next;
            }

            if (*ent).s.eType == ET_MISSILE {
                G_RunMissile(ent, g);
                break 'next;
            }

            if (*ent).s.eType == ET_ITEM || (*ent).physicsObject != 0 {
                G_RunItem(ent, g);
                break 'next;
            }

            if (*ent).s.eType == ET_MOVER {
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
        ent = ent.add(1);
    }
    _end = trap_Milliseconds();

    _start = trap_Milliseconds();
    // perform final fixups on the players
    ent = g_ent(0);
    i = 0;
    while i < g.level.maxclients {
        if (*ent).inuse != 0 {
            ClientEndFrame(ent, g);
        }
        i += 1;
        ent = ent.add(1);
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
            g_printf!(c!("%4i: %s\n"), i, (*g_entity(i as usize)).classname);
            i += 1;
        }
        trap_Cvar_Set(c"g_listEntity", c"0");
    }
}
