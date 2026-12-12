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

const BOT_BEGIN_DELAY_BASE: c_int = 2000;
const BOT_BEGIN_DELAY_INCREMENT: c_int = 1500;

pub const BOT_SPAWN_QUEUE_DEPTH: usize = 16;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct botSpawnQueue_t {
    pub clientNum: c_int,
    pub spawnTime: c_int,
}

//static int			botBeginDelay = 0;  // bk001206 - unused, init

pub fn trap_Cvar_VariableValue(var_name: &CStr) -> f32 {
    let mut buf = [0 as c_char; 128];

    trap_Cvar_VariableStringBuffer(var_name, &mut buf);
    atof(&cstr(&buf))
}

/// Info_SetValueForKey on an info string kept as a CString (the C's
/// string in the G_Alloc pool)
fn info_set(info: &mut CString, key: &CStr, value: &CStr) {
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    Q_strncpyz(&mut buf, info);
    Info_SetValueForKey(&mut buf, key, value);
    *info = cstr(&buf).to_owned();
}

/*
===============
G_ParseInfos
===============
*/
/// Parses the info blocks of buf onto infos, up to max of them in all.
pub fn G_ParseInfos(buf: &[c_char], max: c_int, infos: &mut Vec<CString>, g: &mut Game) {
    let mut token: CString;
    let mut key = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut info = [0 as c_char; MAX_INFO_STRING as usize];
    let mut buf: Option<&[c_char]> = Some(buf);

    loop {
        token = COM_Parse(&mut buf);
        if token.as_bytes().is_empty() {
            break;
        }
        if token.as_bytes() != b"{" {
            com_printf!(c"Missing { in info file\n");
            break;
        }

        if infos.len() == max as usize {
            com_printf!(c"Max infos exceeded\n");
            break;
        }

        info[0] = 0;
        loop {
            token = COM_ParseExt(&mut buf, true);
            if token.as_bytes().is_empty() {
                com_printf!(c"Unexpected end of info file\n");
                break;
            }
            if token.as_bytes() == b"}" {
                break;
            }
            Q_strncpyz(&mut key, &token);

            token = COM_ParseExt(&mut buf, false);
            if token.as_bytes().is_empty() {
                token = CString::from(c"<NULL>");
            }
            Info_SetValueForKey(&mut info, &cstr(&key), &token);
        }
        //NOTE: extra space for arena number
        G_Alloc(
            (cstr(&info).to_bytes().len() + c"\\num\\".to_bytes().len() + va!(c"%d", MAX_ARENAS).to_bytes().len() + 1)
                as c_int,
            g,
        );
        infos.push(cstr(&info).to_owned());
    }
}

/*
===============
G_LoadArenasFromFile
===============
*/
fn G_LoadArenasFromFile(filename: &CStr, g: &mut Game) {
    let len: c_int;
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_ARENAS_TEXT as usize];

    len = trap_FS_FOpenFile(filename, &mut f, FS_READ);
    if f == 0 {
        trap_Printf(&va!(c"^1file not found: %s\n", filename));
        return;
    }
    if len >= MAX_ARENAS_TEXT {
        trap_Printf(&va!(c"^1file too large: %s is %i, max allowed is %i", filename, len, MAX_ARENAS_TEXT));
        trap_FS_FCloseFile(f);
        return;
    }

    trap_FS_Read(&mut buf[..len as usize], f);
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);

    let mut infos = core::mem::take(&mut g.g_arenaInfos);
    G_ParseInfos(&buf, MAX_ARENAS, &mut infos, g);
    g.g_arenaInfos = infos;
}

/*
===============
G_LoadArenas
===============
*/
fn G_LoadArenas(g: &mut Game) {
    let numdirs: c_int;
    let mut arenasFile: vmCvar_t = q3zero::zeroed();
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];
    let mut dirptr: usize;
    let mut i: c_int;
    let mut n: c_int;
    let mut dirlen: c_int;

    g.g_arenaInfos.clear();

    trap_Cvar_Register(Some(&mut arenasFile), c"g_arenasFile", c"", CVAR_INIT | CVAR_ROM);
    if arenasFile.string[0] != 0 {
        G_LoadArenasFromFile(&cstr(&arenasFile.string), g);
    } else {
        G_LoadArenasFromFile(c"scripts/arenas.txt", g);
    }

    // get all arenas from .arena files
    numdirs = trap_FS_GetFileList(c"scripts", c".arena", &mut dirlist);
    dirptr = 0;
    i = 0;
    while i < numdirs {
        if dirptr >= dirlist.len() {
            break;
        }
        let name = cstr(&dirlist[dirptr..]);
        dirlen = name.to_bytes().len() as c_int;
        Q_strncpyz(&mut filename, c"scripts/");
        // strcat in the C (see the module doc)
        Q_strcat(&mut filename, &name);
        G_LoadArenasFromFile(&cstr(&filename), g);
        i += 1;
        dirptr += dirlen as usize + 1;
    }
    trap_Printf(&va!(c"%i arenas parsed\n", (g.g_arenaInfos.len() as c_int)));

    n = 0;
    while n < (g.g_arenaInfos.len() as c_int) {
        info_set(&mut g.g_arenaInfos[n as usize], c"num", &va!(c"%i", n));
        n += 1;
    }
}

/*
===============
G_GetArenaInfoByNumber
===============
*/
pub fn G_GetArenaInfoByMap(map: &CStr, g: &Game) -> Option<CString> {
    let mut n: c_int;

    n = 0;
    while n < (g.g_arenaInfos.len() as c_int) {
        if Q_stricmp(&Info_ValueForKey(&g.g_arenaInfos[n as usize], c"map"), map) == 0 {
            return Some(g.g_arenaInfos[n as usize].clone());
        }
        n += 1;
    }

    None
}

/*
=================
PlayerIntroSound
=================
*/
fn PlayerIntroSound(modelAndSkin: &CStr) {
    let mut model = [0 as c_char; MAX_QPATH as usize];
    let mut skin: usize;

    Q_strncpyz(&mut model, modelAndSkin);
    if let Some(slash) = Q_strrchr(&cstr(&model), b'/' as c_int) {
        model[slash] = 0;
        skin = slash + 1;
    } else {
        skin = 0;
    }

    if Q_stricmp(&cstr(&model[skin..]), c"default") == 0 {
        skin = 0;
    }

    trap_SendConsoleCommand(EXEC_APPEND as c_int, &va!(c"play sound/player/announce/%s.wav\n", cstr(&model[skin..])));
}

/// Whether bot `info`'s "name" is one of the connected bots' (of `team`
/// unless negative): the C's inner loop of G_AddRandomBot
fn bot_in_use(value: &CStr, team: c_int, g: &Game) -> bool {
    let mut i: c_int = 0;
    while i < g.cv.g_maxclients.integer {
        let cl = &g.clients[i as usize];
        if cl.pers.connected != CON_CONNECTED {
            i += 1;
            continue;
        }
        if g.ents[cl.ps.clientNum as usize].r.svFlags & SVF_BOT == 0 {
            i += 1;
            continue;
        }
        if team >= 0 && cl.sess.sessionTeam != team {
            i += 1;
            continue;
        }
        if Q_stricmp(value, &cstr(&cl.pers.netname)) == 0 {
            break;
        }
        i += 1;
    }
    i < g.cv.g_maxclients.integer
}

/*
===============
G_AddRandomBot
===============
*/
pub fn G_AddRandomBot(team: c_int, g: &mut Game) {
    let mut n: c_int;
    let mut num: c_int;
    let skill: f32;
    let mut netname = [0 as c_char; 36];
    let teamstr: &CStr;

    num = 0;
    n = 0;
    while n < (g.g_botInfos.len() as c_int) {
        let value = Info_ValueForKey(&g.g_botInfos[n as usize], c"name");
        //
        if !bot_in_use(&value, team, g) {
            num += 1;
        }
        n += 1;
    }
    num = c_ftoi(random() * num as f32);
    n = 0;
    while n < (g.g_botInfos.len() as c_int) {
        let value = Info_ValueForKey(&g.g_botInfos[n as usize], c"name");
        //
        if !bot_in_use(&value, team, g) {
            num -= 1;
            if num <= 0 {
                skill = trap_Cvar_VariableValue(c"g_spSkill");
                if team == TEAM_RED {
                    teamstr = c"red";
                } else if team == TEAM_BLUE {
                    teamstr = c"blue";
                } else {
                    teamstr = c"";
                }
                Q_strncpyz(&mut netname, &value);
                Q_CleanStr(&mut netname);
                trap_SendConsoleCommand(
                    EXEC_INSERT as c_int,
                    &va!(c"addbot %s %f %s %i\n", netname, skill as f64, teamstr, 0 as c_int),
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
pub fn G_RemoveRandomBot(team: c_int, g: &mut Game) -> c_int {
    let mut i: c_int;
    let mut netname = [0 as c_char; 36];

    i = 0;
    while i < g.cv.g_maxclients.integer {
        let cl = &g.clients[i as usize];
        if cl.pers.connected != CON_CONNECTED {
            i += 1;
            continue;
        }
        if g.ents[cl.ps.clientNum as usize].r.svFlags & SVF_BOT == 0 {
            i += 1;
            continue;
        }
        if team >= 0 && cl.sess.sessionTeam != team {
            i += 1;
            continue;
        }
        netname = cl.pers.netname;
        Q_CleanStr(&mut netname);
        trap_SendConsoleCommand(EXEC_INSERT as c_int, &va!(c"kick %s\n", netname));
        return qtrue as c_int;
    }
    qfalse as c_int
}

/*
===============
G_CountHumanPlayers
===============
*/
pub fn G_CountHumanPlayers(team: c_int, g: &Game) -> c_int {
    let mut i: c_int;
    let mut num: c_int;

    num = 0;
    i = 0;
    while i < g.cv.g_maxclients.integer {
        let cl = &g.clients[i as usize];
        i += 1;
        if cl.pers.connected != CON_CONNECTED {
            continue;
        }
        if g.ents[cl.ps.clientNum as usize].r.svFlags & SVF_BOT != 0 {
            continue;
        }
        if team >= 0 && cl.sess.sessionTeam != team {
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
pub fn G_CountBotPlayers(team: c_int, g: &Game) -> c_int {
    let mut i: c_int;
    let mut n: usize;
    let mut num: c_int;

    num = 0;
    i = 0;
    while i < g.cv.g_maxclients.integer {
        let cl = &g.clients[i as usize];
        i += 1;
        if cl.pers.connected != CON_CONNECTED {
            continue;
        }
        if g.ents[cl.ps.clientNum as usize].r.svFlags & SVF_BOT == 0 {
            continue;
        }
        if team >= 0 && cl.sess.sessionTeam != team {
            continue;
        }
        num += 1;
    }
    n = 0;
    while n < BOT_SPAWN_QUEUE_DEPTH {
        let q = g.botSpawnQueue[n];
        n += 1;
        if q.spawnTime == 0 {
            continue;
        }
        if q.spawnTime > g.level.time {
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

pub fn G_CheckMinimumPlayers(g: &mut Game) {
    let mut minplayers: c_int;
    let mut humanplayers: c_int;
    let mut botplayers: c_int;

    if g.level.intermissiontime != 0 {
        return;
    }
    //only check once each 10 seconds
    if g.checkminimumplayers_time > g.level.time.wrapping_sub(10000) {
        return;
    }
    g.checkminimumplayers_time = g.level.time;
    trap_Cvar_Update(&mut g.cv.bot_minplayers);
    minplayers = g.cv.bot_minplayers.integer;
    if minplayers <= 0 {
        return;
    }

    if g.cv.g_gametype.integer >= GT_TEAM {
        if minplayers >= g.cv.g_maxclients.integer / 2 {
            minplayers = (g.cv.g_maxclients.integer / 2) - 1;
        }

        humanplayers = G_CountHumanPlayers(TEAM_RED, g);
        botplayers = G_CountBotPlayers(TEAM_RED, g);
        //
        if humanplayers + botplayers < minplayers {
            G_AddRandomBot(TEAM_RED, g);
        } else if humanplayers + botplayers > minplayers && botplayers != 0 {
            G_RemoveRandomBot(TEAM_RED, g);
        }
        //
        humanplayers = G_CountHumanPlayers(TEAM_BLUE, g);
        botplayers = G_CountBotPlayers(TEAM_BLUE, g);
        //
        if humanplayers + botplayers < minplayers {
            G_AddRandomBot(TEAM_BLUE, g);
        } else if humanplayers + botplayers > minplayers && botplayers != 0 {
            G_RemoveRandomBot(TEAM_BLUE, g);
        }
    } else if g.cv.g_gametype.integer == GT_TOURNAMENT {
        if minplayers >= g.cv.g_maxclients.integer {
            minplayers = g.cv.g_maxclients.integer - 1;
        }
        humanplayers = G_CountHumanPlayers(-1, g);
        botplayers = G_CountBotPlayers(-1, g);
        //
        if humanplayers + botplayers < minplayers {
            G_AddRandomBot(TEAM_FREE, g);
        } else if humanplayers + botplayers > minplayers && botplayers != 0 {
            // try to remove spectators first
            if G_RemoveRandomBot(TEAM_SPECTATOR, g) == 0 {
                // just remove the bot that is playing
                G_RemoveRandomBot(-1, g);
            }
        }
    } else if g.cv.g_gametype.integer == GT_FFA {
        if minplayers >= g.cv.g_maxclients.integer {
            minplayers = g.cv.g_maxclients.integer - 1;
        }
        humanplayers = G_CountHumanPlayers(TEAM_FREE, g);
        botplayers = G_CountBotPlayers(TEAM_FREE, g);
        //
        if humanplayers + botplayers < minplayers {
            G_AddRandomBot(TEAM_FREE, g);
        } else if humanplayers + botplayers > minplayers && botplayers != 0 {
            G_RemoveRandomBot(TEAM_FREE, g);
        }
    }
}

/*
===============
G_CheckBotSpawn
===============
*/
pub fn G_CheckBotSpawn(g: &mut Game) {
    let mut n: usize;
    let mut userinfo = [0 as c_char; MAX_INFO_VALUE as usize];

    G_CheckMinimumPlayers(g);

    n = 0;
    while n < BOT_SPAWN_QUEUE_DEPTH {
        if g.botSpawnQueue[n].spawnTime == 0 {
            n += 1;
            continue;
        }
        if g.botSpawnQueue[n].spawnTime > g.level.time {
            n += 1;
            continue;
        }
        ClientBegin(g.botSpawnQueue[n].clientNum, g);
        g.botSpawnQueue[n].spawnTime = 0;

        if g.cv.g_gametype.integer == GT_SINGLE_PLAYER {
            trap_GetUserinfo(g.botSpawnQueue[n].clientNum, &mut userinfo);
            PlayerIntroSound(&Info_ValueForKey(&cstr(&userinfo), c"model"));
        }
        n += 1;
    }
}

/*
===============
AddBotToSpawnQueue
===============
*/
fn AddBotToSpawnQueue(clientNum: c_int, delay: c_int, g: &mut Game) {
    let mut n: usize;

    n = 0;
    while n < BOT_SPAWN_QUEUE_DEPTH {
        if g.botSpawnQueue[n].spawnTime == 0 {
            g.botSpawnQueue[n].spawnTime = g.level.time.wrapping_add(delay);
            g.botSpawnQueue[n].clientNum = clientNum;
            return;
        }
        n += 1;
    }

    g_printf!(c"^3Unable to delay spawn\n");
    ClientBegin(clientNum, g);
}

/*
===============
G_RemoveQueuedBotBegin

Called on client disconnect to make sure the delayed spawn
doesn't happen on a freed index
===============
*/
pub fn G_RemoveQueuedBotBegin(clientNum: c_int, g: &mut Game) {
    let mut n: usize;

    n = 0;
    while n < BOT_SPAWN_QUEUE_DEPTH {
        if g.botSpawnQueue[n].clientNum == clientNum {
            g.botSpawnQueue[n].spawnTime = 0;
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
pub fn G_BotConnect(clientNum: c_int, restart: qboolean, g: &mut Game) -> qboolean {
    let mut settings: bot_settings_t = q3zero::zeroed();
    let mut userinfo = [0 as c_char; MAX_INFO_STRING as usize];

    trap_GetUserinfo(clientNum, &mut userinfo);

    Q_strncpyz(&mut settings.characterfile, &Info_ValueForKey(&cstr(&userinfo), c"characterfile"));
    settings.skill = atof(&Info_ValueForKey(&cstr(&userinfo), c"skill"));
    Q_strncpyz(&mut settings.team, &Info_ValueForKey(&cstr(&userinfo), c"team"));

    if BotAISetupClient(clientNum, &mut settings, restart, g) == 0 {
        trap_DropClient(clientNum, c"BotAISetupClient failed", g);
        return qfalse;
    }

    qtrue
}

/*
===============
G_AddBot
===============
*/
fn G_AddBot(name: &CStr, skill: f32, team: &CStr, delay: c_int, altname: &CStr, g: &mut Game) {
    let clientNum: c_int;
    let mut key: &CStr;
    let mut s: CString;
    let mut botname: CString;
    let mut model: CString;
    let mut headmodel: CString;
    let mut userinfo = [0 as c_char; MAX_INFO_STRING as usize];

    // get the botinfo from bots.txt
    let Some(botinfo) = G_GetBotInfoByName(name, g) else {
        g_printf!(c"^1Error: Bot '%s' not defined\n", name);
        return;
    };

    // create the bot's userinfo
    userinfo[0] = 0;

    botname = Info_ValueForKey(&botinfo, c"funname");
    if botname.as_bytes().is_empty() {
        botname = Info_ValueForKey(&botinfo, c"name");
    }
    // check for an alternative name
    if !altname.to_bytes().is_empty() {
        botname = altname.to_owned();
    }
    Info_SetValueForKey(&mut userinfo, c"name", &botname);
    Info_SetValueForKey(&mut userinfo, c"rate", c"25000");
    Info_SetValueForKey(&mut userinfo, c"snaps", c"20");
    Info_SetValueForKey(&mut userinfo, c"skill", &va!(c"%1.2f", skill as f64));

    if skill >= 1.0 && skill < 2.0 {
        Info_SetValueForKey(&mut userinfo, c"handicap", c"50");
    } else if skill >= 2.0 && skill < 3.0 {
        Info_SetValueForKey(&mut userinfo, c"handicap", c"70");
    } else if skill >= 3.0 && skill < 4.0 {
        Info_SetValueForKey(&mut userinfo, c"handicap", c"90");
    }

    key = c"model";
    model = Info_ValueForKey(&botinfo, key);
    if model.as_bytes().is_empty() {
        model = CString::from(c"visor/default");
    }
    Info_SetValueForKey(&mut userinfo, key, &model);
    key = c"team_model";
    Info_SetValueForKey(&mut userinfo, key, &model);

    key = c"headmodel";
    headmodel = Info_ValueForKey(&botinfo, key);
    if headmodel.as_bytes().is_empty() {
        headmodel = model.clone();
    }
    Info_SetValueForKey(&mut userinfo, key, &headmodel);
    key = c"team_headmodel";
    Info_SetValueForKey(&mut userinfo, key, &headmodel);

    key = c"gender";
    s = Info_ValueForKey(&botinfo, key);
    if s.as_bytes().is_empty() {
        s = CString::from(c"male");
    }
    Info_SetValueForKey(&mut userinfo, c"sex", &s);

    key = c"color1";
    s = Info_ValueForKey(&botinfo, key);
    if s.as_bytes().is_empty() {
        s = CString::from(c"4");
    }
    Info_SetValueForKey(&mut userinfo, key, &s);

    key = c"color2";
    s = Info_ValueForKey(&botinfo, key);
    if s.as_bytes().is_empty() {
        s = CString::from(c"5");
    }
    Info_SetValueForKey(&mut userinfo, key, &s);

    s = Info_ValueForKey(&botinfo, c"aifile");
    if s.as_bytes().is_empty() {
        trap_Printf(c"^1Error: bot has no aifile specified\n");
        return;
    }

    // have the server allocate a client slot
    clientNum = trap_BotAllocateClient(g);
    if clientNum == -1 {
        g_printf!(c"^1Unable to add bot.  All player slots are in use.\n");
        g_printf!(c"^1Start server with more 'open' slots (or check setting of sv_maxclients cvar).\n");
        return;
    }

    // initialize the bot settings
    let mut team = team;
    if team.to_bytes().is_empty() {
        if g.cv.g_gametype.integer >= GT_TEAM {
            if PickTeam(clientNum, g) == TEAM_RED {
                team = c"red";
            } else {
                team = c"blue";
            }
        } else {
            team = c"red";
        }
    }
    Info_SetValueForKey(&mut userinfo, c"characterfile", &Info_ValueForKey(&botinfo, c"aifile"));
    Info_SetValueForKey(&mut userinfo, c"skill", &va!(c"%5.2f", skill as f64));
    Info_SetValueForKey(&mut userinfo, c"team", team);

    let bot = &mut g.ents[clientNum as usize];
    bot.r.svFlags |= SVF_BOT;
    bot.inuse = qtrue;

    // register the userinfo
    trap_SetUserinfo(clientNum, &cstr(&userinfo));

    // have it connect to the game as a normal client
    if ClientConnect(clientNum, qtrue, qtrue, g).is_some() {
        return;
    }

    if delay == 0 {
        ClientBegin(clientNum, g);
        return;
    }

    AddBotToSpawnQueue(clientNum, delay, g);
}

/*
===============
Svcmd_AddBot_f
===============
*/
pub fn Svcmd_AddBot_f(g: &mut Game) {
    let skill: f32;
    let delay: c_int;
    let mut name = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut altname = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut string = [0 as c_char; MAX_TOKEN_CHARS as usize];
    let mut team = [0 as c_char; MAX_TOKEN_CHARS as usize];

    // are bots enabled?
    if trap_Cvar_VariableIntegerValue(c"bot_enable") == 0 {
        return;
    }

    // name
    trap_Argv(1, &mut name);
    if name[0] == 0 {
        trap_Printf(c"Usage: Addbot <botname> [skill 1-5] [team] [msec delay] [altname]\n");
        return;
    }

    // skill
    trap_Argv(2, &mut string);
    if string[0] == 0 {
        skill = 4.0;
    } else {
        skill = atof(&cstr(&string));
    }

    // team
    trap_Argv(3, &mut team);

    // delay
    trap_Argv(4, &mut string);
    if string[0] == 0 {
        delay = 0;
    } else {
        delay = atoi(&cstr(&string));
    }

    // alternative name
    trap_Argv(5, &mut altname);

    G_AddBot(&cstr(&name), skill, &cstr(&team), delay, &cstr(&altname), g);

    // if this was issued during gameplay and we are playing locally,
    // go ahead and load the bot's media immediately
    if g.level.time.wrapping_sub(g.level.startTime) > 1000 && trap_Cvar_VariableIntegerValue(c"cl_running") != 0 {
        trap_SendServerCommand(-1, c"loaddefered\n"); // FIXME: spelled wrong, but not changing for demo
    }
}

/*
===============
Svcmd_BotList_f
===============
*/
pub fn Svcmd_BotList_f(g: &mut Game) {
    let mut i: c_int;
    let mut name: CString;
    let mut funname: CString;
    let mut model: CString;
    let mut aifile: CString;

    trap_Printf(c"^1name             model            aifile              funname\n");
    i = 0;
    while i < (g.g_botInfos.len() as c_int) {
        let bi = &g.g_botInfos[i as usize];
        name = Info_ValueForKey(bi, c"name");
        if name.as_bytes().is_empty() {
            name = CString::from(c"UnnamedPlayer");
        }
        funname = Info_ValueForKey(bi, c"funname");
        if funname.as_bytes().is_empty() {
            funname = CString::from(c"");
        }
        model = Info_ValueForKey(bi, c"model");
        if model.as_bytes().is_empty() {
            model = CString::from(c"visor/default");
        }
        aifile = Info_ValueForKey(bi, c"aifile");
        if aifile.as_bytes().is_empty() {
            aifile = CString::from(c"bots/default_c.c");
        }
        trap_Printf(&va!(c"%-16s %-16s %-20s %-20s\n", name, model, aifile, funname));
        i += 1;
    }
}

/*
===============
G_SpawnBots
===============
*/
fn G_SpawnBots(botList: &CStr, baseDelay: c_int, g: &mut Game) {
    let mut skill: f32;
    let mut delay: c_int;
    let mut bots = [0 as c_char; MAX_INFO_VALUE as usize];

    g.podium1 = EntIdx::NONE;
    g.podium2 = EntIdx::NONE;
    g.podium3 = EntIdx::NONE;

    skill = trap_Cvar_VariableValue(c"g_spSkill");
    if skill < 1.0 {
        trap_Cvar_Set(c"g_spSkill", c"1");
        skill = 1.0;
    } else if skill > 5.0 {
        trap_Cvar_Set(c"g_spSkill", c"5");
        skill = 5.0;
    }

    Q_strncpyz(&mut bots, botList);
    let bots_c = cstr(&bots);
    let bots = bots_c.to_bytes();
    let mut p = 0usize;
    delay = baseDelay;
    while p < bots.len() {
        //skip spaces
        while p < bots.len() && bots[p] == b' ' {
            p += 1;
        }

        // mark start of bot name
        let bot = p;

        // skip until space of null
        while p < bots.len() && bots[p] != b' ' {
            p += 1;
        }
        let bot = &bots[bot..p];
        if p < bots.len() {
            p += 1;
        }

        // we must add the bot this way, calling G_AddBot directly at this stage
        // does "Bad Things"
        trap_SendConsoleCommand(
            EXEC_INSERT as c_int,
            &va!(c"addbot %s %f free %i\n", CString::new(bot).unwrap(), skill as f64, delay),
        );

        delay = delay.wrapping_add(BOT_BEGIN_DELAY_INCREMENT);
    }
}

/*
===============
G_LoadBotsFromFile
===============
*/
fn G_LoadBotsFromFile(filename: &CStr, g: &mut Game) {
    let len: c_int;
    let mut f: fileHandle_t = 0;
    let mut buf = [0 as c_char; MAX_BOTS_TEXT as usize];

    len = trap_FS_FOpenFile(filename, &mut f, FS_READ);
    if f == 0 {
        trap_Printf(&va!(c"^1file not found: %s\n", filename));
        return;
    }
    if len >= MAX_BOTS_TEXT {
        trap_Printf(&va!(c"^1file too large: %s is %i, max allowed is %i", filename, len, MAX_BOTS_TEXT));
        trap_FS_FCloseFile(f);
        return;
    }

    trap_FS_Read(&mut buf[..len as usize], f);
    buf[len as usize] = 0;
    trap_FS_FCloseFile(f);

    let mut infos = core::mem::take(&mut g.g_botInfos);
    G_ParseInfos(&buf, MAX_BOTS, &mut infos, g);
    g.g_botInfos = infos;
}

/*
===============
G_LoadBots
===============
*/
fn G_LoadBots(g: &mut Game) {
    let mut botsFile: vmCvar_t = q3zero::zeroed();
    let numdirs: c_int;
    let mut filename = [0 as c_char; 128];
    let mut dirlist = [0 as c_char; 1024];
    let mut dirptr: usize;
    let mut i: c_int;
    let mut dirlen: c_int;

    if trap_Cvar_VariableIntegerValue(c"bot_enable") == 0 {
        return;
    }

    g.g_botInfos.clear();

    trap_Cvar_Register(Some(&mut botsFile), c"g_botsFile", c"", CVAR_INIT | CVAR_ROM);
    if botsFile.string[0] != 0 {
        G_LoadBotsFromFile(&cstr(&botsFile.string), g);
    } else {
        G_LoadBotsFromFile(c"scripts/bots.txt", g);
    }

    // get all bots from .bot files
    numdirs = trap_FS_GetFileList(c"scripts", c".bot", &mut dirlist);
    dirptr = 0;
    i = 0;
    while i < numdirs {
        if dirptr >= dirlist.len() {
            break;
        }
        let name = cstr(&dirlist[dirptr..]);
        dirlen = name.to_bytes().len() as c_int;
        Q_strncpyz(&mut filename, c"scripts/");
        // strcat in the C (see the module doc)
        Q_strcat(&mut filename, &name);
        G_LoadBotsFromFile(&cstr(&filename), g);
        i += 1;
        dirptr += dirlen as usize + 1;
    }
    trap_Printf(&va!(c"%i bots parsed\n", (g.g_botInfos.len() as c_int)));
}

/*
===============
G_GetBotInfoByName
===============
*/
pub fn G_GetBotInfoByName(name: &CStr, g: &Game) -> Option<CString> {
    let mut n: c_int;

    n = 0;
    while n < (g.g_botInfos.len() as c_int) {
        let value = Info_ValueForKey(&g.g_botInfos[n as usize], c"name");
        if Q_stricmp(&value, name) == 0 {
            return Some(g.g_botInfos[n as usize].clone());
        }
        n += 1;
    }

    None
}

/*
===============
G_InitBots
===============
*/
pub fn G_InitBots(restart: qboolean, g: &mut Game) {
    let fragLimit: c_int;
    let timeLimit: c_int;
    let mut strValue: CString;
    let mut basedelay: c_int;
    let mut map = [0 as c_char; MAX_QPATH as usize];
    let mut serverinfo = [0 as c_char; MAX_INFO_STRING as usize];

    G_LoadBots(g);
    G_LoadArenas(g);

    trap_Cvar_Register(Some(&mut g.cv.bot_minplayers), c"bot_minplayers", c"0", CVAR_SERVERINFO);

    if g.cv.g_gametype.integer == GT_SINGLE_PLAYER {
        trap_GetServerinfo(&mut serverinfo);
        Q_strncpyz(&mut map, &Info_ValueForKey(&cstr(&serverinfo), c"mapname"));
        let Some(arenainfo) = G_GetArenaInfoByMap(&cstr(&map), g) else {
            return;
        };

        strValue = Info_ValueForKey(&arenainfo, c"fraglimit");
        fragLimit = atoi(&strValue);
        if fragLimit != 0 {
            trap_Cvar_Set(c"fraglimit", &strValue);
        } else {
            trap_Cvar_Set(c"fraglimit", c"0");
        }

        strValue = Info_ValueForKey(&arenainfo, c"timelimit");
        timeLimit = atoi(&strValue);
        if timeLimit != 0 {
            trap_Cvar_Set(c"timelimit", &strValue);
        } else {
            trap_Cvar_Set(c"timelimit", c"0");
        }

        if fragLimit == 0 && timeLimit == 0 {
            trap_Cvar_Set(c"fraglimit", c"10");
            trap_Cvar_Set(c"timelimit", c"0");
        }

        basedelay = BOT_BEGIN_DELAY_BASE;
        strValue = Info_ValueForKey(&arenainfo, c"special");
        if Q_stricmp(&strValue, c"training") == 0 {
            basedelay += 10000;
        }

        if restart == 0 {
            G_SpawnBots(&Info_ValueForKey(&arenainfo, c"bots"), basedelay, g);
        }
    }
}
