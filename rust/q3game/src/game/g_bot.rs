//! g_bot.c: the bot and arena lists (scripts/bots.txt, *.bot,
//! scripts/arenas.txt, *.arena, parsed into info strings in the G_Alloc
//! pool), adding bots (addbot, the delayed spawn queue, bot_minplayers),
//! botlist, and single player setup (the arena's limits and bots).
//!
//! Found in the C:
//! - G_LoadArenas and G_LoadBots build "scripts/<name>" in a 128-byte
//!   buffer with strcpy and strcat, which overrun it for a file name of
//!   120 characters or more. Here the name is cut to fit (Q_strcat), so
//!   such a file is reported as not found.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

static mut g_numBots: c_int = 0;
static mut g_botInfos: [*mut c_char; MAX_BOTS as usize] = [null_mut(); MAX_BOTS as usize];

#[no_mangle]
pub static mut g_numArenas: c_int = 0;
static mut g_arenaInfos: [*mut c_char; MAX_ARENAS as usize] = [null_mut(); MAX_ARENAS as usize];

const BOT_BEGIN_DELAY_BASE: c_int = 2000;
const BOT_BEGIN_DELAY_INCREMENT: c_int = 1500;

const BOT_SPAWN_QUEUE_DEPTH: usize = 16;

#[repr(C)]
#[derive(Copy, Clone)]
struct botSpawnQueue_t {
    clientNum: c_int,
    spawnTime: c_int,
}

//static int			botBeginDelay = 0;  // bk001206 - unused, init
static mut botSpawnQueue: [botSpawnQueue_t; BOT_SPAWN_QUEUE_DEPTH] =
    [botSpawnQueue_t { clientNum: 0, spawnTime: 0 }; BOT_SPAWN_QUEUE_DEPTH];

#[no_mangle]
pub static mut bot_minplayers: vmCvar_t = unsafe { core::mem::zeroed() };

#[no_mangle]
pub unsafe extern "C" fn trap_Cvar_VariableValue(var_name: *const c_char) -> f32 {
    let mut buf = [0 as c_char; 128];

    trap_Cvar_VariableStringBuffer(var_name, buf.as_mut_ptr(), buf.len() as c_int);
    atof(buf.as_ptr()) as f32
}

/*
===============
G_ParseInfos
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_ParseInfos(mut buf: *mut c_char, max: c_int, infos: *mut *mut c_char) -> c_int {
    let mut token: *mut c_char;
    let mut count: c_int;
    let mut key = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];

    count = 0;

    loop {
        token = COM_Parse(&mut buf);
        if *token == 0 {
            break;
        }
        if strcmp(token, c!("{")) != 0 {
            Com_Printf(c!("Missing { in info file\n"));
            break;
        }

        if count == max {
            Com_Printf(c!("Max infos exceeded\n"));
            break;
        }

        info[0] = 0;
        loop {
            token = COM_ParseExt(&mut buf, qtrue);
            if *token == 0 {
                Com_Printf(c!("Unexpected end of info file\n"));
                break;
            }
            if strcmp(token, c!("}")) == 0 {
                break;
            }
            Q_strncpyz(key.as_mut_ptr(), token, key.len() as c_int);

            token = COM_ParseExt(&mut buf, qfalse);
            if *token == 0 {
                strcpy(token, c!("<NULL>"));
            }
            Info_SetValueForKey(info.as_mut_ptr(), key.as_ptr(), token);
        }
        //NOTE: extra space for arena number
        let slot = infos.offset(count as isize);
        *slot = G_Alloc(
            (strlen(info.as_ptr()) + strlen(c!("\\num\\")) + strlen(va(c!("%d"), MAX_ARENAS)) + 1) as c_int,
        ) as *mut c_char;
        if !(*slot).is_null() {
            strcpy(*slot, info.as_ptr());
            count += 1;
        }
    }
    count
}

/*
===============
G_LoadArenasFromFile
===============
*/
unsafe fn G_LoadArenasFromFile(filename: *mut c_char) {
    let len: c_int;
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_ARENAS_TEXT as usize];

    len = trap_FS_FOpenFile(filename, &mut f, FS_READ);
    if f == 0 {
        trap_Printf(va(c!("^1file not found: %s\n"), filename));
        return;
    }
    if len >= MAX_ARENAS_TEXT {
        trap_Printf(va(c!("^1file too large: %s is %i, max allowed is %i"), filename, len, MAX_ARENAS_TEXT));
        trap_FS_FCloseFile(f);
        return;
    }

    trap_FS_Read(buf.as_mut_ptr() as *mut c_void, len, f);
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);

    g_numArenas += G_ParseInfos(
        buf.as_mut_ptr(),
        MAX_ARENAS - g_numArenas,
        (addr_of_mut!(g_arenaInfos) as *mut *mut c_char).offset(g_numArenas as isize),
    );
}

/*
===============
G_LoadArenas
===============
*/
unsafe fn G_LoadArenas() {
    let numdirs: c_int;
    let mut arenasFile: vmCvar_t = core::mem::zeroed();
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];
    let mut dirptr: *mut c_char;
    let mut i: c_int;
    let mut n: c_int;
    let mut dirlen: c_int;

    g_numArenas = 0;

    trap_Cvar_Register(&mut arenasFile, c!("g_arenasFile"), c!(""), CVAR_INIT | CVAR_ROM);
    if arenasFile.string[0] != 0 {
        G_LoadArenasFromFile(arenasFile.string.as_mut_ptr());
    } else {
        G_LoadArenasFromFile(c!("scripts/arenas.txt") as *mut c_char);
    }

    // get all arenas from .arena files
    numdirs = trap_FS_GetFileList(c!("scripts"), c!(".arena"), dirlist.as_mut_ptr(), 1024);
    dirptr = dirlist.as_mut_ptr();
    i = 0;
    while i < numdirs {
        dirlen = strlen(dirptr) as c_int;
        strcpy(filename.as_mut_ptr(), c!("scripts/"));
        // strcat in the C (see the module doc)
        Q_strcat(filename.as_mut_ptr(), filename.len() as c_int, dirptr);
        G_LoadArenasFromFile(filename.as_mut_ptr());
        i += 1;
        dirptr = dirptr.offset(dirlen as isize + 1);
    }
    trap_Printf(va(c!("%i arenas parsed\n"), g_numArenas));

    n = 0;
    while n < g_numArenas {
        Info_SetValueForKey(g_arenaInfos[n as usize], c!("num"), va(c!("%i"), n));
        n += 1;
    }
}

/*
===============
G_GetArenaInfoByNumber
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_GetArenaInfoByMap(map: *const c_char) -> *const c_char {
    let mut n: c_int;

    n = 0;
    while n < g_numArenas {
        if Q_stricmp(Info_ValueForKey(g_arenaInfos[n as usize], c!("map")), map) == 0 {
            return g_arenaInfos[n as usize];
        }
        n += 1;
    }

    null()
}

/*
=================
PlayerIntroSound
=================
*/
unsafe fn PlayerIntroSound(modelAndSkin: *const c_char) {
    let mut model = [0 as c_char; MAX_QPATH as usize];
    let mut skin: *mut c_char;

    Q_strncpyz(model.as_mut_ptr(), modelAndSkin, model.len() as c_int);
    skin = Q_strrchr(model.as_ptr(), b'/' as c_int);
    if !skin.is_null() {
        *skin = 0;
        skin = skin.add(1);
    } else {
        skin = model.as_mut_ptr();
    }

    if Q_stricmp(skin, c!("default")) == 0 {
        skin = model.as_mut_ptr();
    }

    trap_SendConsoleCommand(EXEC_APPEND, va(c!("play sound/player/announce/%s.wav\n"), skin));
}

/*
===============
G_AddRandomBot
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_AddRandomBot(team: c_int) {
    let mut i: c_int;
    let mut n: c_int;
    let mut num: c_int;
    let skill: f32;
    let mut value: *mut c_char;
    let mut netname = [0 as c_char; 36];
    let teamstr: *const c_char;
    let mut cl: *mut gclient_t;

    num = 0;
    n = 0;
    while n < g_numBots {
        value = Info_ValueForKey(g_botInfos[n as usize], c!("name"));
        //
        i = 0;
        while i < g_maxclients.integer {
            cl = level.clients.offset(i as isize);
            if (*cl).pers.connected != CON_CONNECTED {
                i += 1;
                continue;
            }
            if g_entities[(*cl).ps.clientNum as usize].r.svFlags & SVF_BOT == 0 {
                i += 1;
                continue;
            }
            if team >= 0 && (*cl).sess.sessionTeam != team {
                i += 1;
                continue;
            }
            if Q_stricmp(value, (*cl).pers.netname.as_ptr()) == 0 {
                break;
            }
            i += 1;
        }
        if i >= g_maxclients.integer {
            num += 1;
        }
        n += 1;
    }
    num = c_ftoi(random() * num as f32);
    n = 0;
    while n < g_numBots {
        value = Info_ValueForKey(g_botInfos[n as usize], c!("name"));
        //
        i = 0;
        while i < g_maxclients.integer {
            cl = level.clients.offset(i as isize);
            if (*cl).pers.connected != CON_CONNECTED {
                i += 1;
                continue;
            }
            if g_entities[(*cl).ps.clientNum as usize].r.svFlags & SVF_BOT == 0 {
                i += 1;
                continue;
            }
            if team >= 0 && (*cl).sess.sessionTeam != team {
                i += 1;
                continue;
            }
            if Q_stricmp(value, (*cl).pers.netname.as_ptr()) == 0 {
                break;
            }
            i += 1;
        }
        if i >= g_maxclients.integer {
            num -= 1;
            if num <= 0 {
                skill = trap_Cvar_VariableValue(c!("g_spSkill"));
                if team == TEAM_RED {
                    teamstr = c!("red");
                } else if team == TEAM_BLUE {
                    teamstr = c!("blue");
                } else {
                    teamstr = c!("");
                }
                strncpy(netname.as_mut_ptr(), value, netname.len() - 1);
                netname[netname.len() - 1] = 0;
                Q_CleanStr(netname.as_mut_ptr());
                trap_SendConsoleCommand(
                    EXEC_INSERT,
                    va(c!("addbot %s %f %s %i\n"), netname.as_ptr(), skill as f64, teamstr, 0 as c_int),
                );
                return;
            }
        }
        n += 1;
    }
}

/*
===============
G_RemoveRandomBot
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_RemoveRandomBot(team: c_int) -> c_int {
    let mut i: c_int;
    let mut netname = [0 as c_char; 36];
    let mut cl: *mut gclient_t;

    i = 0;
    while i < g_maxclients.integer {
        cl = level.clients.offset(i as isize);
        if (*cl).pers.connected != CON_CONNECTED {
            i += 1;
            continue;
        }
        if g_entities[(*cl).ps.clientNum as usize].r.svFlags & SVF_BOT == 0 {
            i += 1;
            continue;
        }
        if team >= 0 && (*cl).sess.sessionTeam != team {
            i += 1;
            continue;
        }
        strcpy(netname.as_mut_ptr(), (*cl).pers.netname.as_ptr());
        Q_CleanStr(netname.as_mut_ptr());
        trap_SendConsoleCommand(EXEC_INSERT, va(c!("kick %s\n"), netname.as_ptr()));
        return qtrue;
    }
    qfalse
}

/*
===============
G_CountHumanPlayers
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_CountHumanPlayers(team: c_int) -> c_int {
    let mut i: c_int;
    let mut num: c_int;
    let mut cl: *mut gclient_t;

    num = 0;
    i = 0;
    while i < g_maxclients.integer {
        cl = level.clients.offset(i as isize);
        i += 1;
        if (*cl).pers.connected != CON_CONNECTED {
            continue;
        }
        if g_entities[(*cl).ps.clientNum as usize].r.svFlags & SVF_BOT != 0 {
            continue;
        }
        if team >= 0 && (*cl).sess.sessionTeam != team {
            continue;
        }
        num += 1;
    }
    num
}

/*
===============
G_CountBotPlayers
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_CountBotPlayers(team: c_int) -> c_int {
    let mut i: c_int;
    let mut n: usize;
    let mut num: c_int;
    let mut cl: *mut gclient_t;

    num = 0;
    i = 0;
    while i < g_maxclients.integer {
        cl = level.clients.offset(i as isize);
        i += 1;
        if (*cl).pers.connected != CON_CONNECTED {
            continue;
        }
        if g_entities[(*cl).ps.clientNum as usize].r.svFlags & SVF_BOT == 0 {
            continue;
        }
        if team >= 0 && (*cl).sess.sessionTeam != team {
            continue;
        }
        num += 1;
    }
    n = 0;
    while n < BOT_SPAWN_QUEUE_DEPTH {
        let q = botSpawnQueue[n];
        n += 1;
        if q.spawnTime == 0 {
            continue;
        }
        if q.spawnTime > level.time {
            continue;
        }
        num += 1;
    }
    num
}

/*
===============
G_CheckMinimumPlayers
===============
*/
static mut checkminimumplayers_time: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn G_CheckMinimumPlayers() {
    let mut minplayers: c_int;
    let mut humanplayers: c_int;
    let mut botplayers: c_int;

    if level.intermissiontime != 0 {
        return;
    }
    //only check once each 10 seconds
    if checkminimumplayers_time > level.time.wrapping_sub(10000) {
        return;
    }
    checkminimumplayers_time = level.time;
    trap_Cvar_Update(addr_of_mut!(bot_minplayers));
    minplayers = bot_minplayers.integer;
    if minplayers <= 0 {
        return;
    }

    if g_gametype.integer >= GT_TEAM {
        if minplayers >= g_maxclients.integer / 2 {
            minplayers = (g_maxclients.integer / 2) - 1;
        }

        humanplayers = G_CountHumanPlayers(TEAM_RED);
        botplayers = G_CountBotPlayers(TEAM_RED);
        //
        if humanplayers + botplayers < minplayers {
            G_AddRandomBot(TEAM_RED);
        } else if humanplayers + botplayers > minplayers && botplayers != 0 {
            G_RemoveRandomBot(TEAM_RED);
        }
        //
        humanplayers = G_CountHumanPlayers(TEAM_BLUE);
        botplayers = G_CountBotPlayers(TEAM_BLUE);
        //
        if humanplayers + botplayers < minplayers {
            G_AddRandomBot(TEAM_BLUE);
        } else if humanplayers + botplayers > minplayers && botplayers != 0 {
            G_RemoveRandomBot(TEAM_BLUE);
        }
    } else if g_gametype.integer == GT_TOURNAMENT {
        if minplayers >= g_maxclients.integer {
            minplayers = g_maxclients.integer - 1;
        }
        humanplayers = G_CountHumanPlayers(-1);
        botplayers = G_CountBotPlayers(-1);
        //
        if humanplayers + botplayers < minplayers {
            G_AddRandomBot(TEAM_FREE);
        } else if humanplayers + botplayers > minplayers && botplayers != 0 {
            // try to remove spectators first
            if G_RemoveRandomBot(TEAM_SPECTATOR) == 0 {
                // just remove the bot that is playing
                G_RemoveRandomBot(-1);
            }
        }
    } else if g_gametype.integer == GT_FFA {
        if minplayers >= g_maxclients.integer {
            minplayers = g_maxclients.integer - 1;
        }
        humanplayers = G_CountHumanPlayers(TEAM_FREE);
        botplayers = G_CountBotPlayers(TEAM_FREE);
        //
        if humanplayers + botplayers < minplayers {
            G_AddRandomBot(TEAM_FREE);
        } else if humanplayers + botplayers > minplayers && botplayers != 0 {
            G_RemoveRandomBot(TEAM_FREE);
        }
    }
}

/*
===============
G_CheckBotSpawn
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_CheckBotSpawn() {
    let mut n: usize;
    let mut userinfo = [0 as c_char; MAX_INFO_VALUE as usize];

    G_CheckMinimumPlayers();

    n = 0;
    while n < BOT_SPAWN_QUEUE_DEPTH {
        if botSpawnQueue[n].spawnTime == 0 {
            n += 1;
            continue;
        }
        if botSpawnQueue[n].spawnTime > level.time {
            n += 1;
            continue;
        }
        ClientBegin(botSpawnQueue[n].clientNum);
        botSpawnQueue[n].spawnTime = 0;

        if g_gametype.integer == GT_SINGLE_PLAYER {
            trap_GetUserinfo(botSpawnQueue[n].clientNum, userinfo.as_mut_ptr(), userinfo.len() as c_int);
            PlayerIntroSound(Info_ValueForKey(userinfo.as_ptr(), c!("model")));
        }
        n += 1;
    }
}

/*
===============
AddBotToSpawnQueue
===============
*/
unsafe fn AddBotToSpawnQueue(clientNum: c_int, delay: c_int) {
    let mut n: usize;

    n = 0;
    while n < BOT_SPAWN_QUEUE_DEPTH {
        if botSpawnQueue[n].spawnTime == 0 {
            botSpawnQueue[n].spawnTime = level.time.wrapping_add(delay);
            botSpawnQueue[n].clientNum = clientNum;
            return;
        }
        n += 1;
    }

    G_Printf(c!("^3Unable to delay spawn\n"));
    ClientBegin(clientNum);
}

/*
===============
G_RemoveQueuedBotBegin

Called on client disconnect to make sure the delayed spawn
doesn't happen on a freed index
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_RemoveQueuedBotBegin(clientNum: c_int) {
    let mut n: usize;

    n = 0;
    while n < BOT_SPAWN_QUEUE_DEPTH {
        if botSpawnQueue[n].clientNum == clientNum {
            botSpawnQueue[n].spawnTime = 0;
            return;
        }
        n += 1;
    }
}

/*
===============
G_BotConnect
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_BotConnect(clientNum: c_int, restart: qboolean) -> qboolean {
    let mut settings: bot_settings_t = core::mem::zeroed();
    let mut userinfo = [0 as c_char; MAX_INFO_STRING as usize];

    trap_GetUserinfo(clientNum, userinfo.as_mut_ptr(), userinfo.len() as c_int);

    Q_strncpyz(
        settings.characterfile.as_mut_ptr(),
        Info_ValueForKey(userinfo.as_ptr(), c!("characterfile")),
        settings.characterfile.len() as c_int,
    );
    settings.skill = atof(Info_ValueForKey(userinfo.as_ptr(), c!("skill"))) as f32;
    Q_strncpyz(
        settings.team.as_mut_ptr(),
        Info_ValueForKey(userinfo.as_ptr(), c!("team")),
        settings.team.len() as c_int,
    );

    if BotAISetupClient(clientNum, &mut settings, restart) == 0 {
        trap_DropClient(clientNum, c!("BotAISetupClient failed"));
        return qfalse;
    }

    qtrue
}

/*
===============
G_AddBot
===============
*/
#[allow(unused_assignments)]
unsafe fn G_AddBot(name: *const c_char, skill: f32, mut team: *const c_char, delay: c_int, altname: *mut c_char) {
    let clientNum: c_int;
    let botinfo: *mut c_char;
    let bot: *mut gentity_t;
    let mut key: *const c_char;
    let mut s: *const c_char;
    let mut botname: *const c_char;
    let mut model: *const c_char;
    let mut headmodel: *const c_char;
    let mut userinfo = [0 as c_char; MAX_INFO_STRING as usize];
    let ui = userinfo.as_mut_ptr();

    // get the botinfo from bots.txt
    botinfo = G_GetBotInfoByName(name);
    if botinfo.is_null() {
        G_Printf(c!("^1Error: Bot '%s' not defined\n"), name);
        return;
    }

    // create the bot's userinfo
    userinfo[0] = 0;

    botname = Info_ValueForKey(botinfo, c!("funname"));
    if *botname == 0 {
        botname = Info_ValueForKey(botinfo, c!("name"));
    }
    // check for an alternative name
    if !altname.is_null() && *altname != 0 {
        botname = altname;
    }
    Info_SetValueForKey(ui, c!("name"), botname);
    Info_SetValueForKey(ui, c!("rate"), c!("25000"));
    Info_SetValueForKey(ui, c!("snaps"), c!("20"));
    Info_SetValueForKey(ui, c!("skill"), va(c!("%1.2f"), skill as f64));

    if skill >= 1.0 && skill < 2.0 {
        Info_SetValueForKey(ui, c!("handicap"), c!("50"));
    } else if skill >= 2.0 && skill < 3.0 {
        Info_SetValueForKey(ui, c!("handicap"), c!("70"));
    } else if skill >= 3.0 && skill < 4.0 {
        Info_SetValueForKey(ui, c!("handicap"), c!("90"));
    }

    key = c!("model");
    model = Info_ValueForKey(botinfo, key);
    if *model == 0 {
        model = c!("visor/default");
    }
    Info_SetValueForKey(ui, key, model);
    key = c!("team_model");
    Info_SetValueForKey(ui, key, model);

    key = c!("headmodel");
    headmodel = Info_ValueForKey(botinfo, key);
    if *headmodel == 0 {
        headmodel = model;
    }
    Info_SetValueForKey(ui, key, headmodel);
    key = c!("team_headmodel");
    Info_SetValueForKey(ui, key, headmodel);

    key = c!("gender");
    s = Info_ValueForKey(botinfo, key);
    if *s == 0 {
        s = c!("male");
    }
    Info_SetValueForKey(ui, c!("sex"), s);

    key = c!("color1");
    s = Info_ValueForKey(botinfo, key);
    if *s == 0 {
        s = c!("4");
    }
    Info_SetValueForKey(ui, key, s);

    key = c!("color2");
    s = Info_ValueForKey(botinfo, key);
    if *s == 0 {
        s = c!("5");
    }
    Info_SetValueForKey(ui, key, s);

    s = Info_ValueForKey(botinfo, c!("aifile"));
    if *s == 0 {
        trap_Printf(c!("^1Error: bot has no aifile specified\n"));
        return;
    }

    // have the server allocate a client slot
    clientNum = trap_BotAllocateClient();
    if clientNum == -1 {
        G_Printf(c!("^1Unable to add bot.  All player slots are in use.\n"));
        G_Printf(c!("^1Start server with more 'open' slots (or check setting of sv_maxclients cvar).\n"));
        return;
    }

    // initialize the bot settings
    if team.is_null() || *team == 0 {
        if g_gametype.integer >= GT_TEAM {
            if PickTeam(clientNum) == TEAM_RED {
                team = c!("red");
            } else {
                team = c!("blue");
            }
        } else {
            team = c!("red");
        }
    }
    Info_SetValueForKey(ui, c!("characterfile"), Info_ValueForKey(botinfo, c!("aifile")));
    Info_SetValueForKey(ui, c!("skill"), va(c!("%5.2f"), skill as f64));
    Info_SetValueForKey(ui, c!("team"), team);

    bot = addr_of_mut!(g_entities[clientNum as usize]);
    (*bot).r.svFlags |= SVF_BOT;
    (*bot).inuse = qtrue;

    // register the userinfo
    trap_SetUserinfo(clientNum, ui);

    // have it connect to the game as a normal client
    if !ClientConnect(clientNum, qtrue, qtrue).is_null() {
        return;
    }

    if delay == 0 {
        ClientBegin(clientNum);
        return;
    }

    AddBotToSpawnQueue(clientNum, delay);
}

/*
===============
Svcmd_AddBot_f
===============
*/
#[no_mangle]
pub unsafe extern "C" fn Svcmd_AddBot_f() {
    let skill: f32;
    let delay: c_int;
    let mut name = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut altname = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut string = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut team = [0 as c_char; MAX_TOKEN_CHARS as usize];

    // are bots enabled?
    if trap_Cvar_VariableIntegerValue(c!("bot_enable")) == 0 {
        return;
    }

    // name
    trap_Argv(1, name.as_mut_ptr(), name.len() as c_int);
    if name[0] == 0 {
        trap_Printf(c!("Usage: Addbot <botname> [skill 1-5] [team] [msec delay] [altname]\n"));
        return;
    }

    // skill
    trap_Argv(2, string.as_mut_ptr(), string.len() as c_int);
    if string[0] == 0 {
        skill = 4.0;
    } else {
        skill = atof(string.as_ptr()) as f32;
    }

    // team
    trap_Argv(3, team.as_mut_ptr(), team.len() as c_int);

    // delay
    trap_Argv(4, string.as_mut_ptr(), string.len() as c_int);
    if string[0] == 0 {
        delay = 0;
    } else {
        delay = atoi(string.as_ptr());
    }

    // alternative name
    trap_Argv(5, altname.as_mut_ptr(), altname.len() as c_int);

    G_AddBot(name.as_ptr(), skill, team.as_ptr(), delay, altname.as_mut_ptr());

    // if this was issued during gameplay and we are playing locally,
    // go ahead and load the bot's media immediately
    if level.time.wrapping_sub(level.startTime) > 1000 && trap_Cvar_VariableIntegerValue(c!("cl_running")) != 0 {
        trap_SendServerCommand(-1, c!("loaddefered\n")); // FIXME: spelled wrong, but not changing for demo
    }
}

/*
===============
Svcmd_BotList_f
===============
*/
#[no_mangle]
pub unsafe extern "C" fn Svcmd_BotList_f() {
    let mut i: c_int;
    let mut name = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut funname = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut model = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut aifile = [0 as c_char; MAX_TOKEN_CHARS as usize];

    trap_Printf(c!("^1name             model            aifile              funname\n"));
    i = 0;
    while i < g_numBots {
        let bi = g_botInfos[i as usize];
        strcpy(name.as_mut_ptr(), Info_ValueForKey(bi, c!("name")));
        if name[0] == 0 {
            strcpy(name.as_mut_ptr(), c!("UnnamedPlayer"));
        }
        strcpy(funname.as_mut_ptr(), Info_ValueForKey(bi, c!("funname")));
        if funname[0] == 0 {
            strcpy(funname.as_mut_ptr(), c!(""));
        }
        strcpy(model.as_mut_ptr(), Info_ValueForKey(bi, c!("model")));
        if model[0] == 0 {
            strcpy(model.as_mut_ptr(), c!("visor/default"));
        }
        strcpy(aifile.as_mut_ptr(), Info_ValueForKey(bi, c!("aifile")));
        if aifile[0] == 0 {
            strcpy(aifile.as_mut_ptr(), c!("bots/default_c.c"));
        }
        trap_Printf(va(
            c!("%-16s %-16s %-20s %-20s\n"),
            name.as_ptr(),
            model.as_ptr(),
            aifile.as_ptr(),
            funname.as_ptr(),
        ));
        i += 1;
    }
}

/*
===============
G_SpawnBots
===============
*/
unsafe fn G_SpawnBots(botList: *const c_char, baseDelay: c_int) {
    let mut bot: *mut c_char;
    let mut p: *mut c_char;
    let mut skill: f32;
    let mut delay: c_int;
    let mut bots = [0 as c_char; MAX_INFO_VALUE as usize];

    podium1 = null_mut();
    podium2 = null_mut();
    podium3 = null_mut();

    skill = trap_Cvar_VariableValue(c!("g_spSkill"));
    if skill < 1.0 {
        trap_Cvar_Set(c!("g_spSkill"), c!("1"));
        skill = 1.0;
    } else if skill > 5.0 {
        trap_Cvar_Set(c!("g_spSkill"), c!("5"));
        skill = 5.0;
    }

    Q_strncpyz(bots.as_mut_ptr(), botList, bots.len() as c_int);
    p = bots.as_mut_ptr();
    delay = baseDelay;
    while *p != 0 {
        //skip spaces
        while *p != 0 && *p == b' ' as c_char {
            p = p.add(1);
        }
        if p.is_null() {
            break;
        }

        // mark start of bot name
        bot = p;

        // skip until space of null
        while *p != 0 && *p != b' ' as c_char {
            p = p.add(1);
        }
        if *p != 0 {
            *p = 0;
            p = p.add(1);
        }

        // we must add the bot this way, calling G_AddBot directly at this stage
        // does "Bad Things"
        trap_SendConsoleCommand(EXEC_INSERT, va(c!("addbot %s %f free %i\n"), bot, skill as f64, delay));

        delay = delay.wrapping_add(BOT_BEGIN_DELAY_INCREMENT);
    }
}

/*
===============
G_LoadBotsFromFile
===============
*/
unsafe fn G_LoadBotsFromFile(filename: *mut c_char) {
    let len: c_int;
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_BOTS_TEXT as usize];

    len = trap_FS_FOpenFile(filename, &mut f, FS_READ);
    if f == 0 {
        trap_Printf(va(c!("^1file not found: %s\n"), filename));
        return;
    }
    if len >= MAX_BOTS_TEXT {
        trap_Printf(va(c!("^1file too large: %s is %i, max allowed is %i"), filename, len, MAX_BOTS_TEXT));
        trap_FS_FCloseFile(f);
        return;
    }

    trap_FS_Read(buf.as_mut_ptr() as *mut c_void, len, f);
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);

    g_numBots += G_ParseInfos(
        buf.as_mut_ptr(),
        MAX_BOTS - g_numBots,
        (addr_of_mut!(g_botInfos) as *mut *mut c_char).offset(g_numBots as isize),
    );
}

/*
===============
G_LoadBots
===============
*/
unsafe fn G_LoadBots() {
    let mut botsFile: vmCvar_t = core::mem::zeroed();
    let numdirs: c_int;
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];
    let mut dirptr: *mut c_char;
    let mut i: c_int;
    let mut dirlen: c_int;

    if trap_Cvar_VariableIntegerValue(c!("bot_enable")) == 0 {
        return;
    }

    g_numBots = 0;

    trap_Cvar_Register(&mut botsFile, c!("g_botsFile"), c!(""), CVAR_INIT | CVAR_ROM);
    if botsFile.string[0] != 0 {
        G_LoadBotsFromFile(botsFile.string.as_mut_ptr());
    } else {
        G_LoadBotsFromFile(c!("scripts/bots.txt") as *mut c_char);
    }

    // get all bots from .bot files
    numdirs = trap_FS_GetFileList(c!("scripts"), c!(".bot"), dirlist.as_mut_ptr(), 1024);
    dirptr = dirlist.as_mut_ptr();
    i = 0;
    while i < numdirs {
        dirlen = strlen(dirptr) as c_int;
        strcpy(filename.as_mut_ptr(), c!("scripts/"));
        // strcat in the C (see the module doc)
        Q_strcat(filename.as_mut_ptr(), filename.len() as c_int, dirptr);
        G_LoadBotsFromFile(filename.as_mut_ptr());
        i += 1;
        dirptr = dirptr.offset(dirlen as isize + 1);
    }
    trap_Printf(va(c!("%i bots parsed\n"), g_numBots));
}

/*
===============
G_GetBotInfoByNumber
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_GetBotInfoByNumber(num: c_int) -> *mut c_char {
    if num < 0 || num >= g_numBots {
        trap_Printf(va(c!("^1Invalid bot number: %i\n"), num));
        return null_mut();
    }
    g_botInfos[num as usize]
}

/*
===============
G_GetBotInfoByName
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_GetBotInfoByName(name: *const c_char) -> *mut c_char {
    let mut n: c_int;
    let mut value: *mut c_char;

    n = 0;
    while n < g_numBots {
        value = Info_ValueForKey(g_botInfos[n as usize], c!("name"));
        if Q_stricmp(value, name) == 0 {
            return g_botInfos[n as usize];
        }
        n += 1;
    }

    null_mut()
}

/*
===============
G_InitBots
===============
*/
#[no_mangle]
pub unsafe extern "C" fn G_InitBots(restart: qboolean) {
    let fragLimit: c_int;
    let timeLimit: c_int;
    let arenainfo: *const c_char;
    let mut strValue: *mut c_char;
    let mut basedelay: c_int;
    let mut map = [0 as c_char; MAX_QPATH as usize];
    let mut serverinfo = [0 as c_char; MAX_INFO_STRING as usize];

    G_LoadBots();
    G_LoadArenas();

    trap_Cvar_Register(addr_of_mut!(bot_minplayers), c!("bot_minplayers"), c!("0"), CVAR_SERVERINFO);

    if g_gametype.integer == GT_SINGLE_PLAYER {
        trap_GetServerinfo(serverinfo.as_mut_ptr(), serverinfo.len() as c_int);
        Q_strncpyz(map.as_mut_ptr(), Info_ValueForKey(serverinfo.as_ptr(), c!("mapname")), map.len() as c_int);
        arenainfo = G_GetArenaInfoByMap(map.as_ptr());
        if arenainfo.is_null() {
            return;
        }

        strValue = Info_ValueForKey(arenainfo, c!("fraglimit"));
        fragLimit = atoi(strValue);
        if fragLimit != 0 {
            trap_Cvar_Set(c!("fraglimit"), strValue);
        } else {
            trap_Cvar_Set(c!("fraglimit"), c!("0"));
        }

        strValue = Info_ValueForKey(arenainfo, c!("timelimit"));
        timeLimit = atoi(strValue);
        if timeLimit != 0 {
            trap_Cvar_Set(c!("timelimit"), strValue);
        } else {
            trap_Cvar_Set(c!("timelimit"), c!("0"));
        }

        if fragLimit == 0 && timeLimit == 0 {
            trap_Cvar_Set(c!("fraglimit"), c!("10"));
            trap_Cvar_Set(c!("timelimit"), c!("0"));
        }

        basedelay = BOT_BEGIN_DELAY_BASE;
        strValue = Info_ValueForKey(arenainfo, c!("special"));
        if Q_stricmp(strValue, c!("training")) == 0 {
            basedelay += 10000;
        }

        if restart == 0 {
            G_SpawnBots(Info_ValueForKey(arenainfo, c!("bots")), basedelay);
        }
    }
}
