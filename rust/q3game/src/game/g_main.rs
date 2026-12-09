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

extern "C" {
    fn qsort(
        base: *mut c_void,
        nmemb: usize,
        size: usize,
        compar: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> c_int>,
    );
}

pub static mut level: level_locals_t = unsafe { core::mem::zeroed() };

#[repr(C)]
#[derive(Copy, Clone)]
struct cvarTable_t {
    vmCvar: *mut vmCvar_t,
    cvarName: *const c_char,
    defaultString: *const c_char,
    cvarFlags: c_int,
    modificationCount: c_int, // for tracking changes
    trackChange: qboolean,    // track this variable, and announce if changed
    teamShader: qboolean,     // track and if changed, update shader state
}

pub static mut g_entities: [gentity_t; MAX_GENTITIES as usize] = unsafe { core::mem::zeroed() };
pub static mut g_clients: [gclient_t; MAX_CLIENTS as usize] = unsafe { core::mem::zeroed() };

macro_rules! vm_cvars {
    ($($(#[$m:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$m])*
            pub static mut $name: vmCvar_t = unsafe { core::mem::zeroed() };
        )*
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
            modificationCount: 0,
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
static mut gameCvarTable: [cvarTable_t; GAME_CVAR_TABLE_SIZE] = [
    // don't override the cheat state set by the system
    cv!(addr_of_mut!(g_cheats), "sv_cheats", c!(""), 0, qfalse),
    // noset vars
    cv!(null_mut(), "gamename", GAMEVERSION.as_ptr() as *const c_char, CVAR_SERVERINFO | CVAR_ROM, qfalse),
    cv!(null_mut(), "gamedate", GAMEDATE, CVAR_ROM, qfalse),
    cv!(addr_of_mut!(g_restarted), "g_restarted", c!("0"), CVAR_ROM, qfalse),
    cv!(null_mut(), "sv_mapname", c!(""), CVAR_SERVERINFO | CVAR_ROM, qfalse),
    // latched vars
    cv!(addr_of_mut!(g_gametype), "g_gametype", c!("0"), CVAR_SERVERINFO | CVAR_USERINFO | CVAR_LATCH, qfalse),
    cv!(addr_of_mut!(g_maxclients), "sv_maxclients", c!("8"), CVAR_SERVERINFO | CVAR_LATCH | CVAR_ARCHIVE, qfalse),
    cv!(addr_of_mut!(g_maxGameClients), "g_maxGameClients", c!("0"), CVAR_SERVERINFO | CVAR_LATCH | CVAR_ARCHIVE, qfalse),
    // change anytime vars
    cv!(addr_of_mut!(g_dmflags), "dmflags", c!("0"), CVAR_SERVERINFO | CVAR_ARCHIVE, qtrue),
    cv!(addr_of_mut!(g_fraglimit), "fraglimit", c!("20"), CVAR_SERVERINFO | CVAR_ARCHIVE | CVAR_NORESTART, qtrue),
    cv!(addr_of_mut!(g_timelimit), "timelimit", c!("0"), CVAR_SERVERINFO | CVAR_ARCHIVE | CVAR_NORESTART, qtrue),
    cv!(addr_of_mut!(g_capturelimit), "capturelimit", c!("8"), CVAR_SERVERINFO | CVAR_ARCHIVE | CVAR_NORESTART, qtrue),
    cv!(addr_of_mut!(g_synchronousClients), "g_synchronousClients", c!("0"), CVAR_SYSTEMINFO, qfalse),
    cv!(addr_of_mut!(g_friendlyFire), "g_friendlyFire", c!("0"), CVAR_ARCHIVE, qtrue),
    cv!(addr_of_mut!(g_teamAutoJoin), "g_teamAutoJoin", c!("0"), CVAR_ARCHIVE, qfalse),
    cv!(addr_of_mut!(g_teamForceBalance), "g_teamForceBalance", c!("0"), CVAR_ARCHIVE, qfalse),
    cv!(addr_of_mut!(g_warmup), "g_warmup", c!("20"), CVAR_ARCHIVE, qtrue),
    cv!(addr_of_mut!(g_doWarmup), "g_doWarmup", c!("0"), 0, qtrue),
    cv!(addr_of_mut!(g_log), "g_log", c!("games.log"), CVAR_ARCHIVE, qfalse),
    cv!(addr_of_mut!(g_logSync), "g_logSync", c!("0"), CVAR_ARCHIVE, qfalse),
    cv!(addr_of_mut!(g_password), "g_password", c!(""), CVAR_USERINFO, qfalse),
    cv!(addr_of_mut!(g_banIPs), "g_banIPs", c!(""), CVAR_ARCHIVE, qfalse),
    cv!(addr_of_mut!(g_filterBan), "g_filterBan", c!("1"), CVAR_ARCHIVE, qfalse),
    cv!(addr_of_mut!(g_needpass), "g_needpass", c!("0"), CVAR_SERVERINFO | CVAR_ROM, qfalse),
    cv!(addr_of_mut!(g_dedicated), "dedicated", c!("0"), 0, qfalse),
    cv!(addr_of_mut!(g_speed), "g_speed", c!("320"), 0, qtrue),
    cv!(addr_of_mut!(g_gravity), "g_gravity", c!("800"), 0, qtrue),
    cv!(addr_of_mut!(g_knockback), "g_knockback", c!("1000"), 0, qtrue),
    cv!(addr_of_mut!(g_quadfactor), "g_quadfactor", c!("3"), 0, qtrue),
    cv!(addr_of_mut!(g_weaponRespawn), "g_weaponrespawn", c!("5"), 0, qtrue),
    cv!(addr_of_mut!(g_weaponTeamRespawn), "g_weaponTeamRespawn", c!("30"), 0, qtrue),
    cv!(addr_of_mut!(g_forcerespawn), "g_forcerespawn", c!("20"), 0, qtrue),
    cv!(addr_of_mut!(g_inactivity), "g_inactivity", c!("0"), 0, qtrue),
    cv!(addr_of_mut!(g_debugMove), "g_debugMove", c!("0"), 0, qfalse),
    cv!(addr_of_mut!(g_debugDamage), "g_debugDamage", c!("0"), 0, qfalse),
    cv!(addr_of_mut!(g_debugAlloc), "g_debugAlloc", c!("0"), 0, qfalse),
    cv!(addr_of_mut!(g_motd), "g_motd", c!(""), 0, qfalse),
    cv!(addr_of_mut!(g_blood), "com_blood", c!("1"), 0, qfalse),
    cv!(addr_of_mut!(g_podiumDist), "g_podiumDist", c!("80"), 0, qfalse),
    cv!(addr_of_mut!(g_podiumDrop), "g_podiumDrop", c!("70"), 0, qfalse),
    cv!(addr_of_mut!(g_allowVote), "g_allowVote", c!("1"), CVAR_ARCHIVE, qfalse),
    cv!(addr_of_mut!(g_listEntity), "g_listEntity", c!("0"), 0, qfalse),
    #[cfg(missionpack)]
    cv!(addr_of_mut!(g_obeliskHealth), "g_obeliskHealth", c!("2500"), 0, qfalse),
    #[cfg(missionpack)]
    cv!(addr_of_mut!(g_obeliskRegenPeriod), "g_obeliskRegenPeriod", c!("1"), 0, qfalse),
    #[cfg(missionpack)]
    cv!(addr_of_mut!(g_obeliskRegenAmount), "g_obeliskRegenAmount", c!("15"), 0, qfalse),
    #[cfg(missionpack)]
    cv!(addr_of_mut!(g_obeliskRespawnDelay), "g_obeliskRespawnDelay", c!("10"), CVAR_SERVERINFO, qfalse),
    #[cfg(missionpack)]
    cv!(addr_of_mut!(g_cubeTimeout), "g_cubeTimeout", c!("30"), 0, qfalse),
    #[cfg(missionpack)]
    cv!(addr_of_mut!(g_redteam), "g_redteam", c!("Stroggs"), CVAR_ARCHIVE | CVAR_SERVERINFO | CVAR_USERINFO, qtrue, qtrue),
    #[cfg(missionpack)]
    cv!(addr_of_mut!(g_blueteam), "g_blueteam", c!("Pagans"), CVAR_ARCHIVE | CVAR_SERVERINFO | CVAR_USERINFO, qtrue, qtrue),
    #[cfg(missionpack)]
    cv!(addr_of_mut!(g_singlePlayer), "ui_singlePlayerActive", c!(""), 0, qfalse, qfalse),
    #[cfg(missionpack)]
    cv!(addr_of_mut!(g_enableDust), "g_enableDust", c!("0"), CVAR_SERVERINFO, qtrue, qfalse),
    #[cfg(missionpack)]
    cv!(addr_of_mut!(g_enableBreath), "g_enableBreath", c!("0"), CVAR_SERVERINFO, qtrue, qfalse),
    #[cfg(missionpack)]
    cv!(addr_of_mut!(g_proxMineTimeout), "g_proxMineTimeout", c!("20000"), 0, qfalse),
    cv!(addr_of_mut!(g_smoothClients), "g_smoothClients", c!("1"), 0, qfalse),
    cv!(addr_of_mut!(pmove_fixed), "pmove_fixed", c!("0"), CVAR_SYSTEMINFO, qfalse),
    cv!(addr_of_mut!(pmove_msec), "pmove_msec", c!("8"), CVAR_SYSTEMINFO, qfalse),
    cv!(addr_of_mut!(g_rankings), "g_rankings", c!("0"), 0, qfalse),
];

// bk001129 - made static to avoid aliasing
const gameCvarTableSize: c_int = GAME_CVAR_TABLE_SIZE as c_int;

/// `&level.clients[i]`
#[inline(always)]
unsafe fn client_at(i: c_int) -> *mut gclient_t {
    level.clients.offset(i as isize)
}

/*
================
vmMain

This is the only way control passes into the module.
This must be the very first function compiled into the .q3vm file
================
*/
#[cfg_attr(not(feature = "test-api"), no_mangle)] // the engine dlsyms it; the tests (test-api) call it by path
#[allow(unused_variables)]
pub unsafe extern "C" fn vmMain(
    command: c_int,
    arg0: c_int,
    arg1: c_int,
    arg2: c_int,
    arg3: c_int,
    arg4: c_int,
    arg5: c_int,
    arg6: c_int,
    arg7: c_int,
    arg8: c_int,
    arg9: c_int,
    arg10: c_int,
    arg11: c_int,
) -> isize {
    // command is C's int: as the enum's unsigned view, the same bits
    match command as gameExport_t {
        GAME_INIT => {
            G_InitGame(arg0, arg1, arg2);
            return 0;
        }
        GAME_SHUTDOWN => {
            G_ShutdownGame(arg0);
            return 0;
        }
        GAME_CLIENT_CONNECT => {
            return ClientConnect(arg0, arg1 as qboolean, arg2 as qboolean) as isize;
        }
        GAME_CLIENT_THINK => {
            ClientThink(arg0);
            return 0;
        }
        GAME_CLIENT_USERINFO_CHANGED => {
            ClientUserinfoChanged(arg0);
            return 0;
        }
        GAME_CLIENT_DISCONNECT => {
            ClientDisconnect(arg0);
            return 0;
        }
        GAME_CLIENT_BEGIN => {
            ClientBegin(arg0);
            return 0;
        }
        GAME_CLIENT_COMMAND => {
            ClientCommand(arg0);
            return 0;
        }
        GAME_RUN_FRAME => {
            G_RunFrame(arg0);
            return 0;
        }
        GAME_CONSOLE_COMMAND => {
            return ConsoleCommand() as isize;
        }
        BOTAI_START_FRAME => {
            return BotAIStartFrame(arg0) as isize;
        }
        _ => {}
    }

    -1
}

// G_Printf, G_Error, Com_Error, Com_Printf and G_LogPrintf: the variadic
// entry points (declared in g_local_h.rs for Rust callers)
mod def {
    use super::*;
    // (the names defined here shadow the declarations: those are called
    // as g_local_h::G_Printf ...)

    unsafe extern "C" fn g_printf(fmt: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), fmt, argptr);

        trap_Printf(text.as_ptr());
    }
    #[cfg(module = "q3game")]
    q3shared::variadic!(q3game_G_Printf / 1 => g_printf);
    #[cfg(module = "q3game_mp")]
    q3shared::variadic!(q3game_mp_G_Printf / 1 => g_printf);

    unsafe extern "C" fn g_error(fmt: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), fmt, argptr);

        trap_Error(text.as_ptr());
    }
    #[cfg(module = "q3game")]
    q3shared::variadic!(q3game_G_Error / 1 => g_error);
    #[cfg(module = "q3game_mp")]
    q3shared::variadic!(q3game_mp_G_Error / 1 => g_error);

    //===================================================================

    // #ifndef GAME_HARD_LINKED
    // this is only here so the functions in q_shared.c and bg_*.c can link

    unsafe extern "C" fn com_error(_level: c_int, error: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), error, argptr);

        g_local_h::G_Error(c!("%s"), text.as_ptr());
    }
    #[cfg(not(feature = "test-api"))]
    q3shared::variadic!(Com_Error / 2 => com_error);
    #[cfg(all(feature = "test-api", module = "q3game"))]
    q3shared::variadic!(q3game_Com_Error / 2 => com_error);
    #[cfg(all(feature = "test-api", module = "q3game_mp"))]
    q3shared::variadic!(q3game_mp_Com_Error / 2 => com_error);

    unsafe extern "C" fn com_printf(msg: *const c_char, argptr: VaList) {
        let mut text = [0 as c_char; 1024];

        vsnprintf(text.as_mut_ptr(), text.len(), msg, argptr);

        g_local_h::G_Printf(c!("%s"), text.as_ptr());
    }
    #[cfg(not(feature = "test-api"))]
    q3shared::variadic!(Com_Printf / 1 => com_printf);
    #[cfg(all(feature = "test-api", module = "q3game"))]
    q3shared::variadic!(q3game_Com_Printf / 1 => com_printf);
    #[cfg(all(feature = "test-api", module = "q3game_mp"))]
    q3shared::variadic!(q3game_mp_Com_Printf / 1 => com_printf);

    /*
    =================
    G_LogPrintf

    Print to the logfile with a time stamp if it is open
    =================
    */
    unsafe extern "C" fn g_logprintf(fmt: *const c_char, argptr: VaList) {
        let mut string = [0 as c_char; 1024];
        let min: c_int;
        let tens: c_int;
        let mut sec: c_int;

        sec = level.time / 1000;

        min = sec / 60;
        sec -= min * 60;
        tens = sec / 10;
        sec -= tens * 10;

        Com_sprintf(string.as_mut_ptr(), string.len() as c_int, c!("%3i:%i%i "), min, tens, sec);

        vsnprintf(string.as_mut_ptr().add(7), string.len() - 7, fmt, argptr);

        if g_dedicated.integer != 0 {
            g_local_h::G_Printf(c!("%s"), string.as_ptr().add(7));
        }

        if level.logFile == 0 {
            return;
        }

        trap_FS_Write(string.as_ptr() as *const c_void, strlen(string.as_ptr()) as c_int, level.logFile);
    }
    #[cfg(module = "q3game")]
    q3shared::variadic!(q3game_G_LogPrintf / 1 => g_logprintf);
    #[cfg(module = "q3game_mp")]
    q3shared::variadic!(q3game_mp_G_LogPrintf / 1 => g_logprintf);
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
pub unsafe extern "C" fn G_FindTeams() {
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
    while i < level.num_entities {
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
            (*e).teammaster = e;
            c += 1;
            c2 += 1;
            j = i + 1;
            e2 = e.add(1);
            while j < level.num_entities {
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
                        (*e).teamchain = e2;
                        (*e2).teammaster = e;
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

    G_Printf(c!("%i teams with %i entities\n"), c, c2);
}

pub unsafe extern "C" fn G_RemapTeamShaders() {
    #[cfg(missionpack)]
    {
        let mut string = [0 as c_char; 1024];
        let f: f32 = (level.time as f64 * 0.001) as f32;
        Com_sprintf(string.as_mut_ptr(), string.len() as c_int, c!("team_icon/%s_red"), g_redteam.string.as_ptr());
        AddRemap(c!("textures/ctf2/redteam01"), string.as_ptr(), f);
        AddRemap(c!("textures/ctf2/redteam02"), string.as_ptr(), f);
        Com_sprintf(string.as_mut_ptr(), string.len() as c_int, c!("team_icon/%s_blue"), g_blueteam.string.as_ptr());
        AddRemap(c!("textures/ctf2/blueteam01"), string.as_ptr(), f);
        AddRemap(c!("textures/ctf2/blueteam02"), string.as_ptr(), f);
        trap_SetConfigstring(CS_SHADERSTATE, BuildShaderStateConfig());
    }
}

/*
=================
G_RegisterCvars
=================
*/
pub unsafe extern "C" fn G_RegisterCvars() {
    let mut i: c_int;
    let mut cv: *mut cvarTable_t;
    let mut remapped: qboolean = qfalse;

    i = 0;
    cv = addr_of_mut!(gameCvarTable) as *mut cvarTable_t;
    while i < gameCvarTableSize {
        trap_Cvar_Register((*cv).vmCvar, (*cv).cvarName, (*cv).defaultString, (*cv).cvarFlags);
        if !(*cv).vmCvar.is_null() {
            (*cv).modificationCount = (*(*cv).vmCvar).modificationCount;
        }

        if (*cv).teamShader != 0 {
            remapped = qtrue;
        }
        i += 1;
        cv = cv.add(1);
    }

    if remapped != 0 {
        G_RemapTeamShaders();
    }

    // check some things
    if g_gametype.integer < 0 || g_gametype.integer >= GT_MAX_GAME_TYPE {
        G_Printf(c!("g_gametype %i is out of range, defaulting to 0\n"), g_gametype.integer);
        trap_Cvar_Set(c!("g_gametype"), c!("0"));
    }

    level.warmupModificationCount = g_warmup.modificationCount;
}

/*
=================
G_UpdateCvars
=================
*/
pub unsafe extern "C" fn G_UpdateCvars() {
    let mut i: c_int;
    let mut cv: *mut cvarTable_t;
    let mut remapped: qboolean = qfalse;

    i = 0;
    cv = addr_of_mut!(gameCvarTable) as *mut cvarTable_t;
    while i < gameCvarTableSize {
        if !(*cv).vmCvar.is_null() {
            trap_Cvar_Update((*cv).vmCvar);

            if (*cv).modificationCount != (*(*cv).vmCvar).modificationCount {
                (*cv).modificationCount = (*(*cv).vmCvar).modificationCount;

                if (*cv).trackChange != 0 {
                    trap_SendServerCommand(
                        -1,
                        va(c!("print \"Server: %s changed to %s\n\""), (*cv).cvarName, (*(*cv).vmCvar).string.as_ptr()),
                    );
                }

                if (*cv).teamShader != 0 {
                    remapped = qtrue;
                }
            }
        }
        i += 1;
        cv = cv.add(1);
    }

    if remapped != 0 {
        G_RemapTeamShaders();
    }
}

/*
============
G_InitGame

============
*/
pub unsafe extern "C" fn G_InitGame(levelTime: c_int, randomSeed: c_int, restart: c_int) {
    let mut i: c_int;

    G_Printf(c!("------- Game Initialization -------\n"));
    G_Printf(c!("gamename: %s\n"), GAMEVERSION.as_ptr() as *const c_char);
    G_Printf(c!("gamedate: %s\n"), GAMEDATE);

    srand(randomSeed as u32);

    G_RegisterCvars();

    G_ProcessIPBans();

    G_InitMemory();

    // set some level globals
    memset(addr_of_mut!(level) as *mut c_void, 0, size_of::<level_locals_t>());
    level.time = levelTime;
    level.startTime = levelTime;

    level.snd_fry = G_SoundIndex(c!("sound/player/fry.wav") as *mut c_char); // FIXME standing in lava / slime

    if g_gametype.integer != GT_SINGLE_PLAYER && g_log.string[0] != 0 {
        if g_logSync.integer != 0 {
            trap_FS_FOpenFile(g_log.string.as_ptr(), addr_of_mut!(level.logFile), FS_APPEND_SYNC);
        } else {
            trap_FS_FOpenFile(g_log.string.as_ptr(), addr_of_mut!(level.logFile), FS_APPEND);
        }
        if level.logFile == 0 {
            G_Printf(c!("WARNING: Couldn't open logfile: %s\n"), g_log.string.as_ptr());
        } else {
            let mut serverinfo = [0 as c_char; MAX_INFO_STRING as usize];

            trap_GetServerinfo(serverinfo.as_mut_ptr(), serverinfo.len() as c_int);

            G_LogPrintf(c!("------------------------------------------------------------\n"));
            G_LogPrintf(c!("InitGame: %s\n"), serverinfo.as_ptr());
        }
    } else {
        G_Printf(c!("Not logging to disk.\n"));
    }

    G_InitWorldSession();

    // initialize all entities for this game
    memset(
        addr_of_mut!(g_entities) as *mut c_void,
        0,
        MAX_GENTITIES as usize * size_of::<gentity_t>(),
    );
    level.gentities = addr_of_mut!(g_entities) as *mut gentity_t;

    // initialize all clients for this game
    level.maxclients = g_maxclients.integer;
    memset(addr_of_mut!(g_clients) as *mut c_void, 0, MAX_CLIENTS as usize * size_of::<gclient_t>());
    level.clients = addr_of_mut!(g_clients) as *mut gclient_t;

    // set client fields on player ents
    i = 0;
    while i < level.maxclients {
        g_entities[i as usize].client = level.clients.offset(i as isize);
        i += 1;
    }

    // always leave room for the max number of clients,
    // even if they aren't all used, so numbers inside that
    // range are NEVER anything but clients
    level.num_entities = MAX_CLIENTS;

    // let the server system know where the entites are
    trap_LocateGameData(
        level.gentities,
        level.num_entities,
        size_of::<gentity_t>() as c_int,
        addr_of_mut!((*level.clients).ps),
        size_of::<gclient_t>() as c_int,
    );

    // reserve some spots for dead player bodies
    InitBodyQue();

    ClearRegisteredItems();

    // parse the key/value pairs and spawn gentities
    G_SpawnEntitiesFromString();

    // general initialization
    G_FindTeams();

    // make sure we have flags for CTF, etc
    if g_gametype.integer >= GT_TEAM {
        G_CheckTeamItems();
    }

    SaveRegisteredItems();

    G_Printf(c!("-----------------------------------\n"));

    if g_gametype.integer == GT_SINGLE_PLAYER || trap_Cvar_VariableIntegerValue(c!("com_buildScript")) != 0 {
        G_ModelIndex(SP_PODIUM_MODEL.as_ptr() as *mut c_char);
        G_SoundIndex(c!("sound/player/gurp1.wav") as *mut c_char);
        G_SoundIndex(c!("sound/player/gurp2.wav") as *mut c_char);
    }

    if trap_Cvar_VariableIntegerValue(c!("bot_enable")) != 0 {
        BotAISetup(restart);
        BotAILoadMap(restart);
        G_InitBots(restart as qboolean);
    }

    G_RemapTeamShaders();
}

/*
=================
G_ShutdownGame
=================
*/
pub unsafe extern "C" fn G_ShutdownGame(restart: c_int) {
    G_Printf(c!("==== ShutdownGame ====\n"));

    if level.logFile != 0 {
        G_LogPrintf(c!("ShutdownGame:\n"));
        G_LogPrintf(c!("------------------------------------------------------------\n"));
        trap_FS_FCloseFile(level.logFile);
    }

    // write all the client session data so we can get it back
    G_WriteSessionData();

    if trap_Cvar_VariableIntegerValue(c!("bot_enable")) != 0 {
        BotAIShutdown(restart);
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
pub unsafe extern "C" fn AddTournamentPlayer() {
    let mut i: c_int;
    let mut client: *mut gclient_t;
    let mut nextInLine: *mut gclient_t;

    if level.numPlayingClients >= 2 {
        return;
    }

    // never change during intermission
    if level.intermissiontime != 0 {
        return;
    }

    nextInLine = null_mut();

    i = 0;
    while i < level.maxclients {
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

    level.warmupTime = -1;

    // set them to free-for-all team
    SetTeam(g_ent(nextInLine.offset_from(level.clients) as c_int), c!("f") as *mut c_char);
}

/*
=======================
RemoveTournamentLoser

Make the loser a spectator at the back of the line
=======================
*/
pub unsafe extern "C" fn RemoveTournamentLoser() {
    let clientNum: c_int;

    if level.numPlayingClients != 2 {
        return;
    }

    clientNum = level.sortedClients[1];

    if (*client_at(clientNum)).pers.connected != CON_CONNECTED {
        return;
    }

    // make them a spectator
    SetTeam(g_ent(clientNum), c!("s") as *mut c_char);
}

/*
=======================
AdjustTournamentScores
=======================
*/
pub unsafe extern "C" fn AdjustTournamentScores() {
    let mut clientNum: c_int;

    clientNum = level.sortedClients[0];
    if (*client_at(clientNum)).pers.connected == CON_CONNECTED {
        (*client_at(clientNum)).sess.wins = (*client_at(clientNum)).sess.wins.wrapping_add(1);
        ClientUserinfoChanged(clientNum);
    }

    clientNum = level.sortedClients[1];
    if (*client_at(clientNum)).pers.connected == CON_CONNECTED {
        (*client_at(clientNum)).sess.losses = (*client_at(clientNum)).sess.losses.wrapping_add(1);
        ClientUserinfoChanged(clientNum);
    }
}

/*
=============
SortRanks

=============
*/
pub unsafe extern "C" fn SortRanks(a: *const c_void, b: *const c_void) -> c_int {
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
pub unsafe extern "C" fn CalculateRanks() {
    let mut i: c_int;
    let mut rank: c_int;
    let mut score: c_int;
    let mut newScore: c_int;
    let mut cl: *mut gclient_t;

    level.follow1 = -1;
    level.follow2 = -1;
    level.numConnectedClients = 0;
    level.numNonSpectatorClients = 0;
    level.numPlayingClients = 0;
    level.numVotingClients = 0; // don't count bots
    // for ( i = 0; i < TEAM_NUM_TEAMS; i++ ) level.numteamVotingClients[i] = 0;
    // numteamVotingClients has 2 entries, so the C also zeroes the two
    // fields after it (see the module doc)
    level.numteamVotingClients[0] = 0;
    level.numteamVotingClients[1] = 0;
    level.spawning = qfalse;
    level.numSpawnVars = 0;
    i = 0;
    while i < level.maxclients {
        if (*client_at(i)).pers.connected != CON_DISCONNECTED {
            level.sortedClients[level.numConnectedClients as usize] = i;
            level.numConnectedClients += 1;

            if (*client_at(i)).sess.sessionTeam != TEAM_SPECTATOR {
                level.numNonSpectatorClients += 1;

                // decide if this should be auto-followed
                if (*client_at(i)).pers.connected == CON_CONNECTED {
                    level.numPlayingClients += 1;
                    if g_entities[i as usize].r.svFlags & SVF_BOT == 0 {
                        level.numVotingClients += 1;
                        if (*client_at(i)).sess.sessionTeam == TEAM_RED {
                            level.numteamVotingClients[0] += 1;
                        } else if (*client_at(i)).sess.sessionTeam == TEAM_BLUE {
                            level.numteamVotingClients[1] += 1;
                        }
                    }
                    if level.follow1 == -1 {
                        level.follow1 = i;
                    } else if level.follow2 == -1 {
                        level.follow2 = i;
                    }
                }
            }
        }
        i += 1;
    }

    qsort(
        level.sortedClients.as_mut_ptr() as *mut c_void,
        level.numConnectedClients as usize,
        size_of::<c_int>(),
        Some(SortRanks),
    );

    // set the rank value for all clients that are connected and not spectators
    if g_gametype.integer >= GT_TEAM {
        // in team games, rank is just the order of the teams, 0=red, 1=blue, 2=tied
        i = 0;
        while i < level.numConnectedClients {
            cl = client_at(level.sortedClients[i as usize]);
            if level.teamScores[TEAM_RED as usize] == level.teamScores[TEAM_BLUE as usize] {
                (*cl).ps.persistant[PERS_RANK as usize] = 2;
            } else if level.teamScores[TEAM_RED as usize] > level.teamScores[TEAM_BLUE as usize] {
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
        while i < level.numPlayingClients {
            cl = client_at(level.sortedClients[i as usize]);
            newScore = (*cl).ps.persistant[PERS_SCORE as usize];
            if i == 0 || newScore != score {
                rank = i;
                // assume we aren't tied until the next client is checked
                (*client_at(level.sortedClients[i as usize])).ps.persistant[PERS_RANK as usize] = rank;
            } else {
                // we are tied with the previous client
                (*client_at(level.sortedClients[(i - 1) as usize])).ps.persistant[PERS_RANK as usize] =
                    rank | RANK_TIED_FLAG;
                (*client_at(level.sortedClients[i as usize])).ps.persistant[PERS_RANK as usize] = rank | RANK_TIED_FLAG;
            }
            score = newScore;
            if g_gametype.integer == GT_SINGLE_PLAYER && level.numPlayingClients == 1 {
                (*client_at(level.sortedClients[i as usize])).ps.persistant[PERS_RANK as usize] = rank | RANK_TIED_FLAG;
            }
            i += 1;
        }
    }

    // set the CS_SCORES1/2 configstrings, which will be visible to everyone
    if g_gametype.integer >= GT_TEAM {
        trap_SetConfigstring(CS_SCORES1, va(c!("%i"), level.teamScores[TEAM_RED as usize]));
        trap_SetConfigstring(CS_SCORES2, va(c!("%i"), level.teamScores[TEAM_BLUE as usize]));
    } else if level.numConnectedClients == 0 {
        trap_SetConfigstring(CS_SCORES1, va(c!("%i"), SCORE_NOT_PRESENT));
        trap_SetConfigstring(CS_SCORES2, va(c!("%i"), SCORE_NOT_PRESENT));
    } else if level.numConnectedClients == 1 {
        trap_SetConfigstring(
            CS_SCORES1,
            va(c!("%i"), (*client_at(level.sortedClients[0])).ps.persistant[PERS_SCORE as usize]),
        );
        trap_SetConfigstring(CS_SCORES2, va(c!("%i"), SCORE_NOT_PRESENT));
    } else {
        trap_SetConfigstring(
            CS_SCORES1,
            va(c!("%i"), (*client_at(level.sortedClients[0])).ps.persistant[PERS_SCORE as usize]),
        );
        trap_SetConfigstring(
            CS_SCORES2,
            va(c!("%i"), (*client_at(level.sortedClients[1])).ps.persistant[PERS_SCORE as usize]),
        );
    }

    // see if it is time to end the level
    CheckExitRules();

    // if we are at the intermission, send the new info to everyone
    if level.intermissiontime != 0 {
        SendScoreboardMessageToAllClients();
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
pub unsafe extern "C" fn SendScoreboardMessageToAllClients() {
    let mut i: c_int;

    i = 0;
    while i < level.maxclients {
        if (*client_at(i)).pers.connected == CON_CONNECTED {
            DeathmatchScoreboardMessage(g_ent(i));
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
pub unsafe extern "C" fn MoveClientToIntermission(ent: *mut gentity_t) {
    let client = (*ent).client;
    // take out of follow mode if needed
    if (*client).sess.spectatorState == SPECTATOR_FOLLOW {
        StopFollowing(ent);
    }

    // move to the spot
    VectorCopy(level.intermission_origin.as_ptr(), (*ent).s.origin.as_mut_ptr());
    VectorCopy(level.intermission_origin.as_ptr(), (*client).ps.origin.as_mut_ptr());
    VectorCopy(level.intermission_angle.as_ptr(), (*client).ps.viewangles.as_mut_ptr());
    (*client).ps.pm_type = PM_INTERMISSION;

    // clean up powerup info
    memset(
        (*client).ps.powerups.as_mut_ptr() as *mut c_void,
        0,
        size_of_val(&(*client).ps.powerups),
    );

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
pub unsafe extern "C" fn FindIntermissionPoint() {
    let ent: *mut gentity_t;
    let target: *mut gentity_t;
    let mut dir: vec3_t = [0.0; 3];

    // find the intermission spot
    ent = G_Find(null_mut(), FOFS_classname(), c!("info_player_intermission"));
    if ent.is_null() {
        // the map creator forgot to put in an intermission point...
        SelectSpawnPoint(
            addr_of_mut!(vec3_origin) as *mut vec_t,
            level.intermission_origin.as_mut_ptr(),
            level.intermission_angle.as_mut_ptr(),
        );
    } else {
        VectorCopy((*ent).s.origin.as_ptr(), level.intermission_origin.as_mut_ptr());
        VectorCopy((*ent).s.angles.as_ptr(), level.intermission_angle.as_mut_ptr());
        // if it has a target, look towards it
        if !(*ent).target.is_null() {
            target = G_PickTarget((*ent).target);
            if !target.is_null() {
                VectorSubtract((*target).s.origin.as_ptr(), level.intermission_origin.as_ptr(), dir.as_mut_ptr());
                vectoangles(dir.as_ptr(), level.intermission_angle.as_mut_ptr());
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
pub unsafe extern "C" fn BeginIntermission() {
    let mut i: c_int;
    let mut client: *mut gentity_t;

    if level.intermissiontime != 0 {
        return; // already active
    }

    // if in tournement mode, change the wins / losses
    if g_gametype.integer == GT_TOURNAMENT {
        AdjustTournamentScores();
    }

    level.intermissiontime = level.time;
    FindIntermissionPoint();

    #[cfg(missionpack)]
    {
        if g_singlePlayer.integer != 0 {
            trap_Cvar_Set(c!("ui_singlePlayerActive"), c!("0"));
            UpdateTournamentInfo();
        }
    }
    #[cfg(not(missionpack))]
    {
        // if single player game
        if g_gametype.integer == GT_SINGLE_PLAYER {
            UpdateTournamentInfo();
            SpawnModelsOnVictoryPads();
        }
    }

    // move all clients to the intermission point
    i = 0;
    while i < level.maxclients {
        client = g_ent(i);
        i += 1;
        if (*client).inuse == 0 {
            continue;
        }
        // respawn if dead
        if (*client).health <= 0 {
            respawn(client);
        }
        MoveClientToIntermission(client);
    }

    // send the current scoring to all clients
    SendScoreboardMessageToAllClients();
}

/*
=============
ExitLevel

When the intermission has been exited, the server is either killed
or moved to a new level based on the "nextmap" cvar

=============
*/
pub unsafe extern "C" fn ExitLevel() {
    let mut i: c_int;
    let mut cl: *mut gclient_t;

    //bot interbreeding
    BotInterbreedEndMatch();

    // if we are running a tournement map, kick the loser to spectator status,
    // which will automatically grab the next spectator and restart
    if g_gametype.integer == GT_TOURNAMENT {
        if level.restarted == 0 {
            RemoveTournamentLoser();
            trap_SendConsoleCommand(EXEC_APPEND as c_int, c!("map_restart 0\n"));
            level.restarted = qtrue;
            level.changemap = null_mut();
            level.intermissiontime = 0;
        }
        return;
    }

    trap_SendConsoleCommand(EXEC_APPEND as c_int, c!("vstr nextmap\n"));
    level.changemap = null_mut();
    level.intermissiontime = 0;

    // reset all the scores so we don't enter the intermission again
    level.teamScores[TEAM_RED as usize] = 0;
    level.teamScores[TEAM_BLUE as usize] = 0;
    i = 0;
    while i < g_maxclients.integer {
        cl = client_at(i);
        i += 1;
        if (*cl).pers.connected != CON_CONNECTED {
            continue;
        }
        (*cl).ps.persistant[PERS_SCORE as usize] = 0;
    }

    // we need to do this here before chaning to CON_CONNECTING
    G_WriteSessionData();

    // change all client states to connecting, so the early players into the
    // next level will know the others aren't done reconnecting
    i = 0;
    while i < g_maxclients.integer {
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
pub unsafe extern "C" fn LogExit(string: *const c_char) {
    let mut i: c_int;
    let mut numSorted: c_int;
    let mut cl: *mut gclient_t;
    #[cfg(missionpack)] // bk001205
    let mut won: qboolean = qtrue;
    G_LogPrintf(c!("Exit: %s\n"), string);

    level.intermissionQueued = level.time;

    // this will keep the clients from playing any voice sounds
    // that will get cut off when the queued intermission starts
    trap_SetConfigstring(CS_INTERMISSION, c!("1"));

    // don't send more than 32 scores (FIXME?)
    numSorted = level.numConnectedClients;
    if numSorted > 32 {
        numSorted = 32;
    }

    if g_gametype.integer >= GT_TEAM {
        G_LogPrintf(
            c!("red:%i  blue:%i\n"),
            level.teamScores[TEAM_RED as usize],
            level.teamScores[TEAM_BLUE as usize],
        );
    }

    i = 0;
    while i < numSorted {
        let ping: c_int;

        cl = client_at(level.sortedClients[i as usize]);
        i += 1;

        if (*cl).sess.sessionTeam == TEAM_SPECTATOR {
            continue;
        }
        if (*cl).pers.connected == CON_CONNECTING {
            continue;
        }

        ping = if (*cl).ps.ping < 999 { (*cl).ps.ping } else { 999 };

        G_LogPrintf(
            c!("score: %i  ping: %i  client: %i %s\n"),
            (*cl).ps.persistant[PERS_SCORE as usize],
            ping,
            level.sortedClients[(i - 1) as usize],
            (*cl).pers.netname.as_ptr(),
        );
        #[cfg(missionpack)]
        {
            if g_singlePlayer.integer != 0 && g_gametype.integer == GT_TOURNAMENT {
                if g_entities[cl.offset_from(level.clients) as usize].r.svFlags & SVF_BOT != 0
                    && (*cl).ps.persistant[PERS_RANK as usize] == 0
                {
                    won = qfalse;
                }
            }
        }
    }

    #[cfg(missionpack)]
    {
        if g_singlePlayer.integer != 0 {
            if g_gametype.integer >= GT_CTF {
                won = (level.teamScores[TEAM_RED as usize] > level.teamScores[TEAM_BLUE as usize]) as qboolean;
            }
            trap_SendConsoleCommand(EXEC_APPEND as c_int, if won != 0 { c!("spWin\n") } else { c!("spLose\n") });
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
pub unsafe extern "C" fn CheckIntermissionExit() {
    let mut ready: c_int;
    let mut notReady: c_int;
    let mut i: c_int;
    let mut cl: *mut gclient_t;
    let mut readyMask: c_int;

    if g_gametype.integer == GT_SINGLE_PLAYER {
        return;
    }

    // see which players are ready
    ready = 0;
    notReady = 0;
    readyMask = 0;
    i = 0;
    while i < g_maxclients.integer {
        cl = client_at(i);
        'next: {
            if (*cl).pers.connected != CON_CONNECTED {
                break 'next;
            }
            if g_entities[(*cl).ps.clientNum as usize].r.svFlags & SVF_BOT != 0 {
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
    while i < g_maxclients.integer {
        cl = client_at(i);
        i += 1;
        if (*cl).pers.connected != CON_CONNECTED {
            continue;
        }
        (*cl).ps.stats[STAT_CLIENTS_READY as usize] = readyMask;
    }

    // never exit in less than five seconds
    if level.time < level.intermissiontime.wrapping_add(5000) {
        return;
    }

    // if nobody wants to go, clear timer
    if ready == 0 {
        level.readyToExit = qfalse;
        return;
    }

    // if everyone wants to go, go now
    if notReady == 0 {
        ExitLevel();
        return;
    }

    // the first person to ready starts the ten second timeout
    if level.readyToExit == 0 {
        level.readyToExit = qtrue;
        level.exitTime = level.time;
    }

    // if we have waited ten seconds since at least one player
    // wanted to exit, go ahead
    if level.time < level.exitTime.wrapping_add(10000) {
        return;
    }

    ExitLevel();
}

/*
=============
ScoreIsTied
=============
*/
pub unsafe extern "C" fn ScoreIsTied() -> qboolean {
    let a: c_int;
    let b: c_int;

    if level.numPlayingClients < 2 {
        return qfalse;
    }

    if g_gametype.integer >= GT_TEAM {
        return (level.teamScores[TEAM_RED as usize] == level.teamScores[TEAM_BLUE as usize]) as qboolean;
    }

    a = (*client_at(level.sortedClients[0])).ps.persistant[PERS_SCORE as usize];
    b = (*client_at(level.sortedClients[1])).ps.persistant[PERS_SCORE as usize];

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
pub unsafe extern "C" fn CheckExitRules() {
    let mut i: c_int;
    let mut cl: *mut gclient_t;
    // if at the intermission, wait for all non-bots to
    // signal ready, then go to next level
    if level.intermissiontime != 0 {
        CheckIntermissionExit();
        return;
    }

    if level.intermissionQueued != 0 {
        #[cfg(missionpack)]
        {
            let time: c_int =
                if g_singlePlayer.integer != 0 { SP_INTERMISSION_DELAY_TIME } else { INTERMISSION_DELAY_TIME };
            if level.time.wrapping_sub(level.intermissionQueued) >= time {
                level.intermissionQueued = 0;
                BeginIntermission();
            }
        }
        #[cfg(not(missionpack))]
        {
            if level.time.wrapping_sub(level.intermissionQueued) >= INTERMISSION_DELAY_TIME {
                level.intermissionQueued = 0;
                BeginIntermission();
            }
        }
        return;
    }

    // check for sudden death
    if ScoreIsTied() != 0 {
        // always wait for sudden death
        return;
    }

    if g_timelimit.integer != 0 && level.warmupTime == 0 {
        if level.time.wrapping_sub(level.startTime) >= g_timelimit.integer.wrapping_mul(60000) {
            trap_SendServerCommand(-1, c!("print \"Timelimit hit.\n\""));
            LogExit(c!("Timelimit hit."));
            return;
        }
    }

    if level.numPlayingClients < 2 {
        return;
    }

    if g_gametype.integer < GT_CTF && g_fraglimit.integer != 0 {
        if level.teamScores[TEAM_RED as usize] >= g_fraglimit.integer {
            trap_SendServerCommand(-1, c!("print \"Red hit the fraglimit.\n\""));
            LogExit(c!("Fraglimit hit."));
            return;
        }

        if level.teamScores[TEAM_BLUE as usize] >= g_fraglimit.integer {
            trap_SendServerCommand(-1, c!("print \"Blue hit the fraglimit.\n\""));
            LogExit(c!("Fraglimit hit."));
            return;
        }

        i = 0;
        while i < g_maxclients.integer {
            cl = client_at(i);
            i += 1;
            if (*cl).pers.connected != CON_CONNECTED {
                continue;
            }
            if (*cl).sess.sessionTeam != TEAM_FREE {
                continue;
            }

            if (*cl).ps.persistant[PERS_SCORE as usize] >= g_fraglimit.integer {
                LogExit(c!("Fraglimit hit."));
                trap_SendServerCommand(
                    -1,
                    va(c!("print \"%s^7 hit the fraglimit.\n\""), (*cl).pers.netname.as_ptr()),
                );
                return;
            }
        }
    }

    if g_gametype.integer >= GT_CTF && g_capturelimit.integer != 0 {
        if level.teamScores[TEAM_RED as usize] >= g_capturelimit.integer {
            trap_SendServerCommand(-1, c!("print \"Red hit the capturelimit.\n\""));
            LogExit(c!("Capturelimit hit."));
            return;
        }

        if level.teamScores[TEAM_BLUE as usize] >= g_capturelimit.integer {
            trap_SendServerCommand(-1, c!("print \"Blue hit the capturelimit.\n\""));
            LogExit(c!("Capturelimit hit."));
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
pub unsafe extern "C" fn CheckTournament() {
    // check because we run 3 game frames before calling Connect and/or ClientBegin
    // for clients on a map_restart
    if level.numPlayingClients == 0 {
        return;
    }

    if g_gametype.integer == GT_TOURNAMENT {
        // pull in a spectator if needed
        if level.numPlayingClients < 2 {
            AddTournamentPlayer();
        }

        // if we don't have two players, go back to "waiting for players"
        if level.numPlayingClients != 2 {
            if level.warmupTime != -1 {
                level.warmupTime = -1;
                trap_SetConfigstring(CS_WARMUP, va(c!("%i"), level.warmupTime));
                G_LogPrintf(c!("Warmup:\n"));
            }
            return;
        }

        if level.warmupTime == 0 {
            return;
        }

        // if the warmup is changed at the console, restart it
        if g_warmup.modificationCount != level.warmupModificationCount {
            level.warmupModificationCount = g_warmup.modificationCount;
            level.warmupTime = -1;
        }

        // if all players have arrived, start the countdown
        if level.warmupTime < 0 {
            if level.numPlayingClients == 2 {
                // fudge by -1 to account for extra delays
                level.warmupTime = level.time.wrapping_add(g_warmup.integer.wrapping_sub(1).wrapping_mul(1000));
                trap_SetConfigstring(CS_WARMUP, va(c!("%i"), level.warmupTime));
            }
            return;
        }

        // if the warmup time has counted down, restart
        if level.time > level.warmupTime {
            level.warmupTime = level.warmupTime.wrapping_add(10000);
            trap_Cvar_Set(c!("g_restarted"), c!("1"));
            trap_SendConsoleCommand(EXEC_APPEND as c_int, c!("map_restart 0\n"));
            level.restarted = qtrue;
            return;
        }
    } else if g_gametype.integer != GT_SINGLE_PLAYER && level.warmupTime != 0 {
        let mut counts = [0 as c_int; TEAM_NUM_TEAMS as usize];
        let mut notEnough: qboolean = qfalse;

        if g_gametype.integer > GT_TEAM {
            counts[TEAM_BLUE as usize] = TeamCount(-1, TEAM_BLUE) as c_int;
            counts[TEAM_RED as usize] = TeamCount(-1, TEAM_RED) as c_int;

            if counts[TEAM_RED as usize] < 1 || counts[TEAM_BLUE as usize] < 1 {
                notEnough = qtrue;
            }
        } else if level.numPlayingClients < 2 {
            notEnough = qtrue;
        }

        if notEnough != 0 {
            if level.warmupTime != -1 {
                level.warmupTime = -1;
                trap_SetConfigstring(CS_WARMUP, va(c!("%i"), level.warmupTime));
                G_LogPrintf(c!("Warmup:\n"));
            }
            return; // still waiting for team members
        }

        if level.warmupTime == 0 {
            return;
        }

        // if the warmup is changed at the console, restart it
        if g_warmup.modificationCount != level.warmupModificationCount {
            level.warmupModificationCount = g_warmup.modificationCount;
            level.warmupTime = -1;
        }

        // if all players have arrived, start the countdown
        if level.warmupTime < 0 {
            // fudge by -1 to account for extra delays
            level.warmupTime = level.time.wrapping_add(g_warmup.integer.wrapping_sub(1).wrapping_mul(1000));
            trap_SetConfigstring(CS_WARMUP, va(c!("%i"), level.warmupTime));
            return;
        }

        // if the warmup time has counted down, restart
        if level.time > level.warmupTime {
            level.warmupTime = level.warmupTime.wrapping_add(10000);
            trap_Cvar_Set(c!("g_restarted"), c!("1"));
            trap_SendConsoleCommand(EXEC_APPEND as c_int, c!("map_restart 0\n"));
            level.restarted = qtrue;
            return;
        }
    }
}

/*
==================
CheckVote
==================
*/
pub unsafe extern "C" fn CheckVote() {
    if level.voteExecuteTime != 0 && level.voteExecuteTime < level.time {
        level.voteExecuteTime = 0;
        trap_SendConsoleCommand(EXEC_APPEND as c_int, va(c!("%s\n"), level.voteString.as_ptr()));
    }
    if level.voteTime == 0 {
        return;
    }
    if level.time.wrapping_sub(level.voteTime) >= VOTE_TIME {
        trap_SendServerCommand(-1, c!("print \"Vote failed.\n\""));
    } else {
        // ATVI Q3 1.32 Patch #9, WNF
        if level.voteYes > level.numVotingClients / 2 {
            // execute the command, then remove the vote
            trap_SendServerCommand(-1, c!("print \"Vote passed.\n\""));
            level.voteExecuteTime = level.time.wrapping_add(3000);
        } else if level.voteNo >= level.numVotingClients / 2 {
            // same behavior as a timeout
            trap_SendServerCommand(-1, c!("print \"Vote failed.\n\""));
        } else {
            // still waiting for a majority
            return;
        }
    }
    level.voteTime = 0;
    trap_SetConfigstring(CS_VOTE_TIME, c!(""));
}

/*
==================
PrintTeam
==================
*/
pub unsafe extern "C" fn PrintTeam(team: c_int, message: *mut c_char) {
    let mut i: c_int;

    i = 0;
    while i < level.maxclients {
        if (*client_at(i)).sess.sessionTeam != team {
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
pub unsafe extern "C" fn SetLeader(team: c_int, client: c_int) {
    let mut i: c_int;

    if (*client_at(client)).pers.connected == CON_DISCONNECTED {
        PrintTeam(team, va(c!("print \"%s is not connected\n\""), (*client_at(client)).pers.netname.as_ptr()));
        return;
    }
    if (*client_at(client)).sess.sessionTeam != team {
        PrintTeam(
            team,
            va(c!("print \"%s is not on the team anymore\n\""), (*client_at(client)).pers.netname.as_ptr()),
        );
        return;
    }
    i = 0;
    while i < level.maxclients {
        if (*client_at(i)).sess.sessionTeam != team {
            i += 1;
            continue;
        }
        if (*client_at(i)).sess.teamLeader != 0 {
            (*client_at(i)).sess.teamLeader = qfalse;
            ClientUserinfoChanged(i);
        }
        i += 1;
    }
    (*client_at(client)).sess.teamLeader = qtrue;
    ClientUserinfoChanged(client);
    PrintTeam(team, va(c!("print \"%s is the new team leader\n\""), (*client_at(client)).pers.netname.as_ptr()));
}

/*
==================
CheckTeamLeader
==================
*/
pub unsafe extern "C" fn CheckTeamLeader(team: c_int) {
    let mut i: c_int;

    i = 0;
    while i < level.maxclients {
        if (*client_at(i)).sess.sessionTeam != team {
            i += 1;
            continue;
        }
        if (*client_at(i)).sess.teamLeader != 0 {
            break;
        }
        i += 1;
    }
    if i >= level.maxclients {
        i = 0;
        while i < level.maxclients {
            if (*client_at(i)).sess.sessionTeam != team {
                i += 1;
                continue;
            }
            if g_entities[i as usize].r.svFlags & SVF_BOT == 0 {
                (*client_at(i)).sess.teamLeader = qtrue;
                break;
            }
            i += 1;
        }
        i = 0;
        while i < level.maxclients {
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
pub unsafe extern "C" fn CheckTeamVote(team: c_int) {
    let cs_offset: usize;

    if team == TEAM_RED {
        cs_offset = 0;
    } else if team == TEAM_BLUE {
        cs_offset = 1;
    } else {
        return;
    }

    if level.teamVoteTime[cs_offset] == 0 {
        return;
    }
    if level.time.wrapping_sub(level.teamVoteTime[cs_offset]) >= VOTE_TIME {
        trap_SendServerCommand(-1, c!("print \"Team vote failed.\n\""));
    } else {
        if level.teamVoteYes[cs_offset] > level.numteamVotingClients[cs_offset] / 2 {
            // execute the command, then remove the vote
            trap_SendServerCommand(-1, c!("print \"Team vote passed.\n\""));
            //
            if Q_strncmp(c!("leader"), level.teamVoteString[cs_offset].as_ptr(), 6) == 0 {
                //set the team leader
                SetLeader(team, atoi(level.teamVoteString[cs_offset].as_ptr().add(7)));
            } else {
                trap_SendConsoleCommand(EXEC_APPEND as c_int, va(c!("%s\n"), level.teamVoteString[cs_offset].as_ptr()));
            }
        } else if level.teamVoteNo[cs_offset] >= level.numteamVotingClients[cs_offset] / 2 {
            // same behavior as a timeout
            trap_SendServerCommand(-1, c!("print \"Team vote failed.\n\""));
        } else {
            // still waiting for a majority
            return;
        }
    }
    level.teamVoteTime[cs_offset] = 0;
    trap_SetConfigstring(CS_TEAMVOTE_TIME + cs_offset as c_int, c!(""));
}

/*
==================
CheckCvars
==================
*/
static mut lastMod: c_int = -1;

pub unsafe extern "C" fn CheckCvars() {
    if g_password.modificationCount != lastMod {
        lastMod = g_password.modificationCount;
        if g_password.string[0] != 0 && Q_stricmp(g_password.string.as_ptr(), c!("none")) != 0 {
            trap_Cvar_Set(c!("g_needpass"), c!("1"));
        } else {
            trap_Cvar_Set(c!("g_needpass"), c!("0"));
        }
    }
}

/*
=============
G_RunThink

Runs thinking code for this frame if necessary
=============
*/
pub unsafe extern "C" fn G_RunThink(ent: *mut gentity_t) {
    let thinktime: f32;

    thinktime = (*ent).nextthink as f32;
    if thinktime <= 0.0 {
        return;
    }
    if thinktime > level.time as f32 {
        return;
    }

    (*ent).nextthink = 0;
    if (*ent).think.is_none() {
        G_Error(c!("NULL ent->think"));
    }
    if let Some(think) = (*ent).think {
        think(ent);
    }
}

/*
================
G_RunFrame

Advances the non-player objects in the world
================
*/
pub unsafe extern "C" fn G_RunFrame(levelTime: c_int) {
    let mut i: c_int;
    let mut ent: *mut gentity_t;
    let _msec: c_int;
    let mut _start: c_int;
    let mut _end: c_int;

    // if we are waiting for the level to restart, do nothing
    if level.restarted != 0 {
        return;
    }

    level.framenum = level.framenum.wrapping_add(1);
    level.previousTime = level.time;
    level.time = levelTime;
    _msec = level.time.wrapping_sub(level.previousTime);

    // get any cvar changes
    G_UpdateCvars();

    //
    // go through all allocated objects
    //
    _start = trap_Milliseconds();
    ent = g_ent(0);
    i = 0;
    while i < level.num_entities {
        'next: {
            if (*ent).inuse == 0 {
                break 'next;
            }

            // clear events that are too old
            if level.time.wrapping_sub((*ent).eventTime) > EVENT_VALID_MSEC {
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
                    G_FreeEntity(ent);
                    break 'next;
                } else if (*ent).unlinkAfterEvent != 0 {
                    // items that will respawn will hide themselves after their pickup event
                    (*ent).unlinkAfterEvent = qfalse;
                    trap_UnlinkEntity(ent);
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
                G_RunMissile(ent);
                break 'next;
            }

            if (*ent).s.eType == ET_ITEM || (*ent).physicsObject != 0 {
                G_RunItem(ent);
                break 'next;
            }

            if (*ent).s.eType == ET_MOVER {
                G_RunMover(ent);
                break 'next;
            }

            if i < MAX_CLIENTS {
                G_RunClient(ent);
                break 'next;
            }

            G_RunThink(ent);
        }
        i += 1;
        ent = ent.add(1);
    }
    _end = trap_Milliseconds();

    _start = trap_Milliseconds();
    // perform final fixups on the players
    ent = g_ent(0);
    i = 0;
    while i < level.maxclients {
        if (*ent).inuse != 0 {
            ClientEndFrame(ent);
        }
        i += 1;
        ent = ent.add(1);
    }
    _end = trap_Milliseconds();

    // see if it is time to do a tournement restart
    CheckTournament();

    // see if it is time to end the level
    CheckExitRules();

    // update to team status?
    CheckTeamStatus();

    // cancel vote if timed out
    CheckVote();

    // check team votes
    CheckTeamVote(TEAM_RED);
    CheckTeamVote(TEAM_BLUE);

    // for tracking changes
    CheckCvars();

    if g_listEntity.integer != 0 {
        i = 0;
        while i < MAX_GENTITIES {
            G_Printf(c!("%4i: %s\n"), i, g_entities[i as usize].classname);
            i += 1;
        }
        trap_Cvar_Set(c!("g_listEntity"), c!("0"));
    }
}
