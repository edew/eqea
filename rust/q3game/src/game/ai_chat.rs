//! ai_chat.c: the bots' chats (entering and leaving the game, the start
//! and end of a level, deaths, kills, being hit, random chats) built from
//! the bot's chat file with BotAI_BotInitialChat, and the helpers that
//! fill in their variables (names from the rankings, a random opponent,
//! the map title, weapon names).
//!
//! The C evaluates the arguments of each BotAI_BotInitialChat call right
//! to left (GCC, x86-64), and some of them call rand() or the engine
//! (BotRandomOpponentName, BotRandomWeaponName, EasyClientName ...): here
//! they are evaluated into locals in that order, last argument first.
//!
//! Found in the C:
//! - BotChat_HitTalking and BotChatTest pass the client number that last
//!   hurt the bot (lasthurt_client) to BotWeaponNameForMeansOfDeath, not
//!   the means of death. Kept.
//! - The ranking functions (BotIsFirstInRankings, BotIsLastInRankings,
//!   BotFirstClientInRankings, BotLastClientInRankings) read the player
//!   state BotAI_GetClientState fills without checking that it did: for a
//!   client with a config string whose entity is not in use, the C reads
//!   an uninitialised (or the previous client's) player state. Here the
//!   player state starts zeroed (score 0) for the function and keeps the
//!   previous client's otherwise, as the C's does when its stack held one.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;
use q3core::cstr_raw::cstr;

/// `BotEntityVisible(bs->entitynum, bs->eye, bs->viewangles, fov, ent)`
fn bot_entity_visible(bs: usize, fov: f32, ent: c_int, g: &mut Game) -> f32 {
    let b = g.bs(bs);
    let (entitynum, eye, viewangles) = (b.entitynum, b.eye, b.viewangles);
    BotEntityVisible(entitynum, &eye, &viewangles, fov, ent, g)
}

const TIME_BETWEENCHATTING: f32 = 25.0;

/// `g_entities[ent].client`
fn gclient(g: &Game, ent: c_int) -> &gclient_t {
    &g.clients[g.ents[ent as usize].client.n()]
}

/*
==================
BotNumActivePlayers
==================
*/
pub fn BotNumActivePlayers(g: &mut Game) -> c_int {
    let mut num: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];

    if g.ai.BotNumActivePlayers_maxclients == 0 {
        g.ai.BotNumActivePlayers_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    num = 0;
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.BotNumActivePlayers_maxclients {
            break;
        }
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if cstr(&buf).to_bytes().is_empty() || Info_ValueForKey(&cstr(&buf), c"n").to_bytes().is_empty() {
            continue;
        }
        //skip spectators
        if atoi(&Info_ValueForKey(&cstr(&buf), c"t")) == TEAM_SPECTATOR {
            continue;
        }
        //
        num += 1;
    }
    num
}

/*
==================
BotIsFirstInRankings
==================
*/
pub fn BotIsFirstInRankings(bs: usize, g: &mut Game) -> c_int {
    let score: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    let mut ps: playerState_t = q3zero::zeroed();

    if g.ai.BotIsFirstInRankings_maxclients == 0 {
        g.ai.BotIsFirstInRankings_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    score = g.bs(bs).cur_ps.persistant[PERS_SCORE as usize];
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.BotIsFirstInRankings_maxclients {
            break;
        }
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if cstr(&buf).to_bytes().is_empty() || Info_ValueForKey(&cstr(&buf), c"n").to_bytes().is_empty() {
            continue;
        }
        //skip spectators
        if atoi(&Info_ValueForKey(&cstr(&buf), c"t")) == TEAM_SPECTATOR {
            continue;
        }
        //
        BotAI_GetClientState(i, &mut ps, g);
        if score < ps.persistant[PERS_SCORE as usize] {
            return qfalse as c_int;
        }
    }
    qtrue as c_int
}

/*
==================
BotIsLastInRankings
==================
*/
pub fn BotIsLastInRankings(bs: usize, g: &mut Game) -> c_int {
    let score: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    let mut ps: playerState_t = q3zero::zeroed();

    if g.ai.BotIsLastInRankings_maxclients == 0 {
        g.ai.BotIsLastInRankings_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    score = g.bs(bs).cur_ps.persistant[PERS_SCORE as usize];
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.BotIsLastInRankings_maxclients {
            break;
        }
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if cstr(&buf).to_bytes().is_empty() || Info_ValueForKey(&cstr(&buf), c"n").to_bytes().is_empty() {
            continue;
        }
        //skip spectators
        if atoi(&Info_ValueForKey(&cstr(&buf), c"t")) == TEAM_SPECTATOR {
            continue;
        }
        //
        BotAI_GetClientState(i, &mut ps, g);
        if score > ps.persistant[PERS_SCORE as usize] {
            return qfalse as c_int;
        }
    }
    qtrue as c_int
}

/*
==================
BotFirstClientInRankings
==================
*/
pub fn BotFirstClientInRankings(g: &mut Game) -> CString {
    let mut bestscore: c_int;
    let mut bestclient: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    let mut ps: playerState_t = q3zero::zeroed();

    if g.ai.BotFirstClientInRankings_maxclients == 0 {
        g.ai.BotFirstClientInRankings_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    bestscore = -999999;
    bestclient = 0;
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.BotFirstClientInRankings_maxclients {
            break;
        }
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if cstr(&buf).to_bytes().is_empty() || Info_ValueForKey(&cstr(&buf), c"n").to_bytes().is_empty() {
            continue;
        }
        //skip spectators
        if atoi(&Info_ValueForKey(&cstr(&buf), c"t")) == TEAM_SPECTATOR {
            continue;
        }
        //
        BotAI_GetClientState(i, &mut ps, g);
        if ps.persistant[PERS_SCORE as usize] > bestscore {
            bestscore = ps.persistant[PERS_SCORE as usize];
            bestclient = i;
        }
    }
    let mut name = [0 as c_char; 32];
    EasyClientName(bestclient, &mut name);
    cstr(&name).to_owned()
}

/*
==================
BotLastClientInRankings
==================
*/
pub fn BotLastClientInRankings(g: &mut Game) -> CString {
    let mut worstscore: c_int;
    let mut bestclient: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    let mut ps: playerState_t = q3zero::zeroed();

    if g.ai.BotLastClientInRankings_maxclients == 0 {
        g.ai.BotLastClientInRankings_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    worstscore = 999999;
    bestclient = 0;
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.BotLastClientInRankings_maxclients {
            break;
        }
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if cstr(&buf).to_bytes().is_empty() || Info_ValueForKey(&cstr(&buf), c"n").to_bytes().is_empty() {
            continue;
        }
        //skip spectators
        if atoi(&Info_ValueForKey(&cstr(&buf), c"t")) == TEAM_SPECTATOR {
            continue;
        }
        //
        BotAI_GetClientState(i, &mut ps, g);
        if ps.persistant[PERS_SCORE as usize] < worstscore {
            worstscore = ps.persistant[PERS_SCORE as usize];
            bestclient = i;
        }
    }
    let mut name = [0 as c_char; 32];
    EasyClientName(bestclient, &mut name);
    cstr(&name).to_owned()
}

/*
==================
BotRandomOpponentName
==================
*/
pub fn BotRandomOpponentName(bs: usize, g: &mut Game) -> CString {
    let mut count: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    let mut opponents = [0 as c_int; MAX_CLIENTS as usize];
    let mut numopponents: c_int;
    let mut name = [0 as c_char; 32];

    if g.ai.BotRandomOpponentName_maxclients == 0 {
        g.ai.BotRandomOpponentName_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    numopponents = 0;
    opponents[0] = 0;
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.BotRandomOpponentName_maxclients {
            break;
        }
        if i == g.bs(bs).client {
            continue;
        }
        //
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if cstr(&buf).to_bytes().is_empty() || Info_ValueForKey(&cstr(&buf), c"n").to_bytes().is_empty() {
            continue;
        }
        //skip spectators
        if atoi(&Info_ValueForKey(&cstr(&buf), c"t")) == TEAM_SPECTATOR {
            continue;
        }
        //skip team mates
        if BotSameTeam(bs, i, g) != 0 {
            continue;
        }
        //
        opponents[numopponents as usize] = i;
        numopponents += 1;
    }
    count = c_ftoi(random() * numopponents as f32);
    for i in 0..numopponents as usize {
        count = count.wrapping_sub(1);
        if count <= 0 {
            EasyClientName(opponents[i], &mut name);
            return cstr(&name).to_owned();
        }
    }
    EasyClientName(opponents[0], &mut name);
    cstr(&name).to_owned()
}

/*
==================
BotMapTitle
==================
*/
pub fn BotMapTitle(_g: &mut Game) -> CString {
    let mut info = [0 as c_char; 1024];
    let mut mapname = [0 as c_char; 128];

    trap_GetServerinfo(&mut info);

    // strncpy(mapname, ..., 128 - 1) with the last byte zeroed
    let value = Info_ValueForKey(&cstr(&info), c"mapname");
    let n = value.to_bytes().len().min(128 - 1);
    for (d, &b) in mapname.iter_mut().zip(&value.to_bytes()[..n]) {
        *d = b as c_char;
    }
    cstr(&mapname).to_owned()
}

/*
==================
BotWeaponNameForMeansOfDeath
==================
*/
pub fn BotWeaponNameForMeansOfDeath(mod_: c_int) -> &'static CStr {
    match mod_ {
        MOD_SHOTGUN => c"Shotgun",
        MOD_GAUNTLET => c"Gauntlet",
        MOD_MACHINEGUN => c"Machinegun",
        MOD_GRENADE | MOD_GRENADE_SPLASH => c"Grenade Launcher",
        MOD_ROCKET | MOD_ROCKET_SPLASH => c"Rocket Launcher",
        MOD_PLASMA | MOD_PLASMA_SPLASH => c"Plasmagun",
        MOD_RAILGUN => c"Railgun",
        MOD_LIGHTNING => c"Lightning Gun",
        MOD_BFG | MOD_BFG_SPLASH => c"BFG10K",
        #[cfg(missionpack)]
        MOD_NAIL => c"Nailgun",
        #[cfg(missionpack)]
        MOD_CHAINGUN => c"Chaingun",
        #[cfg(missionpack)]
        MOD_PROXIMITY_MINE => c"Proximity Launcher",
        #[cfg(missionpack)]
        MOD_KAMIKAZE => c"Kamikaze",
        #[cfg(missionpack)]
        MOD_JUICED => c"Prox mine",
        MOD_GRAPPLE => c"Grapple",
        _ => c"[unknown weapon]",
    }
}

/*
==================
BotRandomWeaponName
==================
*/
pub fn BotRandomWeaponName() -> &'static CStr {
    let rnd: c_int;

    #[cfg(missionpack)]
    {
        rnd = c_ftoi(random() * 11.9);
    }
    #[cfg(not(missionpack))]
    {
        rnd = c_ftoi(random() * 8.9);
    }
    match rnd {
        0 => c"Gauntlet",
        1 => c"Shotgun",
        2 => c"Machinegun",
        3 => c"Grenade Launcher",
        4 => c"Rocket Launcher",
        5 => c"Plasmagun",
        6 => c"Railgun",
        7 => c"Lightning Gun",
        #[cfg(missionpack)]
        8 => c"Nailgun",
        #[cfg(missionpack)]
        9 => c"Chaingun",
        #[cfg(missionpack)]
        10 => c"Proximity Launcher",
        _ => c"BFG10K",
    }
}

/*
==================
BotVisibleEnemies
==================
*/
pub fn BotVisibleEnemies(bs: usize, g: &mut Game) -> c_int {
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    for i in 0..MAX_CLIENTS {
        if i == g.bs(bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //
        if entinfo.valid == 0 {
            continue;
        }
        //if the enemy isn't dead and the enemy isn't the bot self
        if EntityIsDead(&entinfo, g) != 0 || entinfo.number == g.bs(bs).entitynum {
            continue;
        }
        //if the enemy is invisible and not shooting
        if EntityIsInvisible(&entinfo) != 0 && EntityIsShooting(&entinfo) == 0 {
            continue;
        }
        //if on the same team
        if BotSameTeam(bs, i, g) != 0 {
            continue;
        }
        //check if the enemy is visible
        vis = bot_entity_visible(bs, 360.0, i, g);
        if vis > 0.0 {
            return qtrue as c_int;
        }
    }
    qfalse as c_int
}

/*
==================
BotValidChatPosition
==================
*/
pub fn BotValidChatPosition(bs: usize, g: &mut Game) -> c_int {
    let mut point: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut trace: bsp_trace_t = q3zero::zeroed();

    //if the bot is dead all positions are valid
    if BotIsDead(bs, g) != 0 {
        return qtrue as c_int;
    }
    //never start chatting with a powerup
    if g.bs(bs).inventory[INVENTORY_QUAD as usize] != 0
        || g.bs(bs).inventory[INVENTORY_HASTE as usize] != 0
        || g.bs(bs).inventory[INVENTORY_INVISIBILITY as usize] != 0
        || g.bs(bs).inventory[INVENTORY_REGEN as usize] != 0
        || g.bs(bs).inventory[INVENTORY_FLIGHT as usize] != 0
    {
        return qfalse as c_int;
    }
    //must be on the ground
    //if (bs->cur_ps.groundEntityNum != ENTITYNUM_NONE) return qfalse as c_int;
    //do not chat if in lava or slime
    VectorCopy(&g.bs(bs).origin, &mut point);
    point[2] -= 24.0;
    let entitynum = g.bs(bs).entitynum;
    if trap_PointContents(&point, entitynum, g) & (CONTENTS_LAVA | CONTENTS_SLIME) != 0 {
        return qfalse as c_int;
    }
    //do not chat if under water
    VectorCopy(&g.bs(bs).origin, &mut point);
    point[2] += 32.0;
    if trap_PointContents(&point, entitynum, g) & MASK_WATER != 0 {
        return qfalse as c_int;
    }
    //must be standing on the world entity
    VectorCopy(&g.bs(bs).origin, &mut start);
    VectorCopy(&g.bs(bs).origin, &mut end);
    start[2] += 1.0;
    end[2] -= 10.0;
    trap_AAS_PresenceTypeBoundingBox(PRESENCE_CROUCH, &mut mins, &mut maxs);
    let client = g.bs(bs).client;
    BotAI_Trace(
        &mut trace,
        &start,
        &mins,
        &maxs,
        &end,
        client,
        MASK_SOLID,
        g,
    );
    if trace.ent != ENTITYNUM_WORLD {
        return qfalse as c_int;
    }
    //the bot is in a position where it can chat
    qtrue as c_int
}

/*
==================
BotChat_EnterGame
==================
*/
pub fn BotChat_EnterGame(bs: usize, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if g.bs(bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    //don't chat in teamplay
    if TeamPlayIsOn(g) != 0 {
        return qfalse as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_ENTEREXITGAME, 0.0, 1.0);
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd {
            return qfalse as c_int;
        }
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    if BotValidChatPosition(bs, g) == 0 {
        return qfalse as c_int;
    }
    let a4 = BotMapTitle(g);
    let a1 = BotRandomOpponentName(bs, g);
    EasyClientName(g.bs(bs).client, &mut name);
    let a0 = cstr(&name);
    botai_initial_chat!(
        g,
        bs,
        c"game_enter",
        a0,                  // 0
        a1,                  // 1
        c"[invalid var]", // 2
        c"[invalid var]", // 3
        a4,                  // 4
    );
    g.bs(bs).lastchat_time = FloatTime(g);
    g.bs(bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_ExitGame
==================
*/
pub fn BotChat_ExitGame(bs: usize, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if g.bs(bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    //don't chat in teamplay
    if TeamPlayIsOn(g) != 0 {
        return qfalse as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_ENTEREXITGAME, 0.0, 1.0);
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd {
            return qfalse as c_int;
        }
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    //
    let a4 = BotMapTitle(g);
    let a1 = BotRandomOpponentName(bs, g);
    EasyClientName(g.bs(bs).client, &mut name);
    let a0 = cstr(&name);
    botai_initial_chat!(
        g,
        bs,
        c"game_exit",
        a0,                  // 0
        a1,                  // 1
        c"[invalid var]", // 2
        c"[invalid var]", // 3
        a4,                  // 4
    );
    g.bs(bs).lastchat_time = FloatTime(g);
    g.bs(bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_StartLevel
==================
*/
pub fn BotChat_StartLevel(bs: usize, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if BotIsObserver(bs, g) != 0 {
        return qfalse as c_int;
    }
    if g.bs(bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    //don't chat in teamplay
    if TeamPlayIsOn(g) != 0 {
        trap_EA_Command(g.bs(bs).client, c"vtaunt", g);
        return qfalse as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_STARTENDLEVEL, 0.0, 1.0);
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd {
            return qfalse as c_int;
        }
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    EasyClientName(g.bs(bs).client, &mut name);
    let a0 = cstr(&name);
    botai_initial_chat!(
        g,
        bs,
        c"level_start",
        a0, // 0
    );
    g.bs(bs).lastchat_time = FloatTime(g);
    g.bs(bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_EndLevel
==================
*/
pub fn BotChat_EndLevel(bs: usize, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if BotIsObserver(bs, g) != 0 {
        return qfalse as c_int;
    }
    if g.bs(bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    // teamplay
    if TeamPlayIsOn(g) != 0 {
        if BotIsFirstInRankings(bs, g) != 0 {
            trap_EA_Command(g.bs(bs).client, c"vtaunt", g);
        }
        return qtrue as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_STARTENDLEVEL, 0.0, 1.0);
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd {
            return qfalse as c_int;
        }
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    //
    if BotIsFirstInRankings(bs, g) != 0 {
        let a4 = BotMapTitle(g);
        let a3 = BotLastClientInRankings(g);
        let a1 = BotRandomOpponentName(bs, g);
        EasyClientName(g.bs(bs).client, &mut name);
        let a0 = cstr(&name);
        botai_initial_chat!(
            g,
            bs,
            c"level_end_victory",
            a0,                  // 0
            a1,                  // 1
            c"[invalid var]", // 2
            a3,                  // 3
            a4,                  // 4
        );
    } else if BotIsLastInRankings(bs, g) != 0 {
        let a4 = BotMapTitle(g);
        let a2 = BotFirstClientInRankings(g);
        let a1 = BotRandomOpponentName(bs, g);
        EasyClientName(g.bs(bs).client, &mut name);
        let a0 = cstr(&name);
        botai_initial_chat!(
            g,
            bs,
            c"level_end_lose",
            a0,                  // 0
            a1,                  // 1
            a2,                  // 2
            c"[invalid var]", // 3
            a4,                  // 4
        );
    } else {
        let a4 = BotMapTitle(g);
        let a3 = BotLastClientInRankings(g);
        let a2 = BotFirstClientInRankings(g);
        let a1 = BotRandomOpponentName(bs, g);
        EasyClientName(g.bs(bs).client, &mut name);
        let a0 = cstr(&name);
        botai_initial_chat!(
            g,
            bs,
            c"level_end",
            a0, // 0
            a1, // 1
            a2, // 2
            a3, // 3
            a4, // 4
        );
    }
    g.bs(bs).lastchat_time = FloatTime(g);
    g.bs(bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/// MISSIONPACK's extra case in BotChat_Death and BotChat_Kill:
/// `bs->botdeathtype == MOD_KAMIKAZE && trap_BotNumInitialChats(bs->cs, type)`
#[cfg(missionpack)]
fn kamikaze_chat(bs: usize, type_: &CStr, g: &mut Game) -> bool {
    g.bs(bs).botdeathtype == MOD_KAMIKAZE && trap_BotNumInitialChats(g.bs(bs).cs, type_) != 0
}
#[cfg(not(missionpack))]
fn kamikaze_chat(_bs: usize, _type: &CStr, _g: &mut Game) -> bool {
    false
}

/*
==================
BotChat_Death
==================
*/
pub fn BotChat_Death(bs: usize, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if g.bs(bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_DEATH, 0.0, 1.0);
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    //if fast chatting is off
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd {
            return qfalse as c_int;
        }
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    //
    if g.bs(bs).lastkilledby >= 0 && g.bs(bs).lastkilledby < MAX_CLIENTS {
        EasyClientName(g.bs(bs).lastkilledby, &mut name);
    } else {
        Q_strncpyz(&mut name, c"[world]");
    }
    let name_p = cstr(&name);
    let weapname = BotWeaponNameForMeansOfDeath(g.bs(bs).botdeathtype);
    //
    if TeamPlayIsOn(g) != 0 && BotSameTeam(bs, g.bs(bs).lastkilledby, g) != 0 {
        if g.bs(bs).lastkilledby == g.bs(bs).client {
            return qfalse as c_int;
        }
        botai_initial_chat!(g, bs, c"death_teammate", name_p);
        g.bs(bs).chatto = CHAT_TEAM;
    } else {
        //teamplay
        if TeamPlayIsOn(g) != 0 {
            trap_EA_Command(g.bs(bs).client, c"vtaunt", g);
            return qtrue as c_int;
        }
        //
        if g.bs(bs).botdeathtype == MOD_WATER {
            {
                let a0 = BotRandomOpponentName(bs, g);
                botai_initial_chat!(g, bs, c"death_drown", a0);
            }
        } else if g.bs(bs).botdeathtype == MOD_SLIME {
            {
                let a0 = BotRandomOpponentName(bs, g);
                botai_initial_chat!(g, bs, c"death_slime", a0);
            }
        } else if g.bs(bs).botdeathtype == MOD_LAVA {
            {
                let a0 = BotRandomOpponentName(bs, g);
                botai_initial_chat!(g, bs, c"death_lava", a0);
            }
        } else if g.bs(bs).botdeathtype == MOD_FALLING {
            {
                let a0 = BotRandomOpponentName(bs, g);
                botai_initial_chat!(g, bs, c"death_cratered", a0);
            }
        } else if g.bs(bs).botsuicide != 0 //all other suicides by own weapon
            || g.bs(bs).botdeathtype == MOD_CRUSH
            || g.bs(bs).botdeathtype == MOD_SUICIDE
            || g.bs(bs).botdeathtype == MOD_TARGET_LASER
            || g.bs(bs).botdeathtype == MOD_TRIGGER_HURT
            || g.bs(bs).botdeathtype == MOD_UNKNOWN
        {
            {
                let a0 = BotRandomOpponentName(bs, g);
                botai_initial_chat!(g, bs, c"death_suicide", a0);
            }
        } else if g.bs(bs).botdeathtype == MOD_TELEFRAG {
            botai_initial_chat!(g, bs, c"death_telefrag", name_p);
        } else if kamikaze_chat(bs, c"death_kamikaze", g) {
            botai_initial_chat!(g, bs, c"death_kamikaze", name_p);
        } else if (g.bs(bs).botdeathtype == MOD_GAUNTLET
            || g.bs(bs).botdeathtype == MOD_RAILGUN
            || g.bs(bs).botdeathtype == MOD_BFG
            || g.bs(bs).botdeathtype == MOD_BFG_SPLASH)
            && random() < 0.5
        {
            if g.bs(bs).botdeathtype == MOD_GAUNTLET {
                botai_initial_chat!(
                    g,
                    bs,
                    c"death_gauntlet",
                    name_p,                                           // 0
                    weapname, // 1
                );
            } else if g.bs(bs).botdeathtype == MOD_RAILGUN {
                botai_initial_chat!(
                    g,
                    bs,
                    c"death_rail",
                    name_p,                                           // 0
                    weapname, // 1
                );
            } else {
                botai_initial_chat!(
                    g,
                    bs,
                    c"death_bfg",
                    name_p,                                           // 0
                    weapname, // 1
                );
            }
        }
        //choose between insult and praise
        else if random() < trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_INSULT, 0.0, 1.0) {
            botai_initial_chat!(
                g,
                bs,
                c"death_insult",
                name_p,                                           // 0
                weapname, // 1
            );
        } else {
            botai_initial_chat!(
                g,
                bs,
                c"death_praise",
                name_p,                                           // 0
                weapname, // 1
            );
        }
        g.bs(bs).chatto = CHAT_ALL;
    }
    g.bs(bs).lastchat_time = FloatTime(g);
    qtrue as c_int
}

/*
==================
BotChat_Kill
==================
*/
pub fn BotChat_Kill(bs: usize, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if g.bs(bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_KILL, 0.0, 1.0);
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    //if fast chat is off
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd {
            return qfalse as c_int;
        }
    }
    if g.bs(bs).lastkilledplayer == g.bs(bs).client {
        return qfalse as c_int;
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    if BotValidChatPosition(bs, g) == 0 {
        return qfalse as c_int;
    }
    //
    if BotVisibleEnemies(bs, g) != 0 {
        return qfalse as c_int;
    }
    //
    EasyClientName(g.bs(bs).lastkilledplayer, &mut name);
    let name_p = cstr(&name);
    //
    g.bs(bs).chatto = CHAT_ALL;
    if TeamPlayIsOn(g) != 0 && BotSameTeam(bs, g.bs(bs).lastkilledplayer, g) != 0 {
        botai_initial_chat!(g, bs, c"kill_teammate", name_p);
        g.bs(bs).chatto = CHAT_TEAM;
    } else {
        //don't chat in teamplay
        if TeamPlayIsOn(g) != 0 {
            trap_EA_Command(g.bs(bs).client, c"vtaunt", g);
            return qfalse as c_int; // don't wait
        }
        //
        if g.bs(bs).enemydeathtype == MOD_GAUNTLET {
            botai_initial_chat!(g, bs, c"kill_gauntlet", name_p);
        } else if g.bs(bs).enemydeathtype == MOD_RAILGUN {
            botai_initial_chat!(g, bs, c"kill_rail", name_p);
        } else if g.bs(bs).enemydeathtype == MOD_TELEFRAG {
            botai_initial_chat!(g, bs, c"kill_telefrag", name_p);
        } else if kamikaze_chat(bs, c"kill_kamikaze", g) {
            botai_initial_chat!(g, bs, c"kill_kamikaze", name_p);
        }
        //choose between insult and praise
        else if random() < trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_INSULT, 0.0, 1.0) {
            botai_initial_chat!(g, bs, c"kill_insult", name_p);
        } else {
            botai_initial_chat!(g, bs, c"kill_praise", name_p);
        }
    }
    g.bs(bs).lastchat_time = FloatTime(g);
    qtrue as c_int
}

/*
==================
BotChat_EnemySuicide
==================
*/
pub fn BotChat_EnemySuicide(bs: usize, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if g.bs(bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    //
    rnd = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_KILL, 0.0, 1.0);
    //don't chat in teamplay
    if TeamPlayIsOn(g) != 0 {
        return qfalse as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    //if fast chat is off
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd {
            return qfalse as c_int;
        }
    }
    if BotValidChatPosition(bs, g) == 0 {
        return qfalse as c_int;
    }
    //
    if BotVisibleEnemies(bs, g) != 0 {
        return qfalse as c_int;
    }
    //
    if g.bs(bs).enemy >= 0 {
        EasyClientName(g.bs(bs).enemy, &mut name);
    } else {
        Q_strncpyz(&mut name, c"");
    }
    botai_initial_chat!(g, bs, c"enemy_suicide", cstr(&name));
    g.bs(bs).lastchat_time = FloatTime(g);
    g.bs(bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_HitTalking
==================
*/
pub fn BotChat_HitTalking(bs: usize, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let weap: &CStr;
    let lasthurt_client: c_int;
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if g.bs(bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    lasthurt_client = { let c = g.bs(bs).client; gclient(g, c) }.lasthurt_client;
    if lasthurt_client == 0 {
        return qfalse as c_int;
    }
    if lasthurt_client == g.bs(bs).client {
        return qfalse as c_int;
    }
    //
    if lasthurt_client < 0 || lasthurt_client >= MAX_CLIENTS {
        return qfalse as c_int;
    }
    //
    rnd = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_HITTALKING, 0.0, 1.0);
    //don't chat in teamplay
    if TeamPlayIsOn(g) != 0 {
        return qfalse as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    //if fast chat is off
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd * 0.5 {
            return qfalse as c_int;
        }
    }
    if BotValidChatPosition(bs, g) == 0 {
        return qfalse as c_int;
    }
    //
    ClientName({ let c = g.bs(bs).client; gclient(g, c) }.lasthurt_client, &mut name);
    weap = BotWeaponNameForMeansOfDeath({ let c = g.bs(bs).client; gclient(g, c) }.lasthurt_client);
    //
    botai_initial_chat!(g, bs, c"hit_talking", cstr(&name), weap);
    g.bs(bs).lastchat_time = FloatTime(g);
    g.bs(bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_HitNoDeath
==================
*/
pub fn BotChat_HitNoDeath(bs: usize, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let weap: &CStr;
    let rnd: f32;
    let lasthurt_client: c_int;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    lasthurt_client = { let c = g.bs(bs).client; gclient(g, c) }.lasthurt_client;
    if lasthurt_client == 0 {
        return qfalse as c_int;
    }
    if lasthurt_client == g.bs(bs).client {
        return qfalse as c_int;
    }
    //
    if lasthurt_client < 0 || lasthurt_client >= MAX_CLIENTS {
        return qfalse as c_int;
    }
    //
    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if g.bs(bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_HITNODEATH, 0.0, 1.0);
    //don't chat in teamplay
    if TeamPlayIsOn(g) != 0 {
        return qfalse as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    //if fast chat is off
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd * 0.5 {
            return qfalse as c_int;
        }
    }
    if BotValidChatPosition(bs, g) == 0 {
        return qfalse as c_int;
    }
    //
    if BotVisibleEnemies(bs, g) != 0 {
        return qfalse as c_int;
    }
    //
    BotEntityInfo(g.bs(bs).enemy, &mut entinfo);
    if EntityIsShooting(&entinfo) != 0 {
        return qfalse as c_int;
    }
    //
    ClientName(lasthurt_client, &mut name);
    weap = BotWeaponNameForMeansOfDeath({ let c = g.bs(bs).client; gclient(g, c) }.lasthurt_mod);
    //
    botai_initial_chat!(g, bs, c"hit_nodeath", cstr(&name), weap);
    g.bs(bs).lastchat_time = FloatTime(g);
    g.bs(bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_HitNoKill
==================
*/
pub fn BotChat_HitNoKill(bs: usize, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let weap: &CStr;
    let rnd: f32;
    let mut entinfo: aas_entityinfo_t = q3zero::zeroed();

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if g.bs(bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_HITNOKILL, 0.0, 1.0);
    //don't chat in teamplay
    if TeamPlayIsOn(g) != 0 {
        return qfalse as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    //if fast chat is off
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd * 0.5 {
            return qfalse as c_int;
        }
    }
    if BotValidChatPosition(bs, g) == 0 {
        return qfalse as c_int;
    }
    //
    if BotVisibleEnemies(bs, g) != 0 {
        return qfalse as c_int;
    }
    //
    BotEntityInfo(g.bs(bs).enemy, &mut entinfo);
    if EntityIsShooting(&entinfo) != 0 {
        return qfalse as c_int;
    }
    //
    ClientName(g.bs(bs).enemy, &mut name);
    weap = BotWeaponNameForMeansOfDeath({ let c = g.bs(bs).enemy; gclient(g, c) }.lasthurt_mod);
    //
    botai_initial_chat!(g, bs, c"hit_nokill", cstr(&name), weap);
    g.bs(bs).lastchat_time = FloatTime(g);
    g.bs(bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_Random
==================
*/
pub fn BotChat_Random(bs: usize, g: &mut Game) -> c_int {
    let rnd: f32;
    let mut name = [0 as c_char; 32];

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if BotIsObserver(bs, g) != 0 {
        return qfalse as c_int;
    }
    if g.bs(bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    //don't chat when doing something important :)
    if g.bs(bs).ltgtype == LTG_TEAMHELP || g.bs(bs).ltgtype == LTG_TEAMACCOMPANY || g.bs(bs).ltgtype == LTG_RUSHBASE {
        return qfalse as c_int;
    }
    //
    rnd = trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_RANDOM, 0.0, 1.0);
    if random() > g.bs(bs).thinktime * 0.1 {
        return qfalse as c_int;
    }
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd {
            return qfalse as c_int;
        }
        if random() > 0.25 {
            return qfalse as c_int;
        }
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    //
    if BotValidChatPosition(bs, g) == 0 {
        return qfalse as c_int;
    }
    //
    if BotVisibleEnemies(bs, g) != 0 {
        return qfalse as c_int;
    }
    //
    if g.bs(bs).lastkilledplayer == g.bs(bs).client {
        let opponent = BotRandomOpponentName(bs, g);
        Q_strncpyz(&mut name, &opponent);
    } else {
        EasyClientName(g.bs(bs).lastkilledplayer, &mut name);
    }
    if TeamPlayIsOn(g) != 0 {
        trap_EA_Command(g.bs(bs).client, c"vtaunt", g);
        return qfalse as c_int; // don't wait
    }
    //
    if random() < trap_Characteristic_BFloat(g.bs(bs).character, CHARACTERISTIC_CHAT_MISC, 0.0, 1.0) {
        let a5 = BotRandomWeaponName();
        let a4 = BotMapTitle(g);
        let a0 = BotRandomOpponentName(bs, g);
        botai_initial_chat!(
            g,
            bs,
            c"random_misc",
            a0,                  // 0
            cstr(&name),         // 1
            c"[invalid var]", // 2
            c"[invalid var]", // 3
            a4,                  // 4
            a5,                  // 5
        );
    } else {
        let a5 = BotRandomWeaponName();
        let a4 = BotMapTitle(g);
        let a0 = BotRandomOpponentName(bs, g);
        botai_initial_chat!(
            g,
            bs,
            c"random_insult",
            a0,                  // 0
            cstr(&name),         // 1
            c"[invalid var]", // 2
            c"[invalid var]", // 3
            a4,                  // 4
            a5,                  // 5
        );
    }
    g.bs(bs).lastchat_time = FloatTime(g);
    g.bs(bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChatTime
==================
*/
pub fn BotChatTime(bs: usize, g: &mut Game) -> f32 {
    let _cpm: c_int;

    _cpm = trap_Characteristic_BInteger(g.bs(bs).character, CHARACTERISTIC_CHAT_CPM, 1, 4000);

    2.0 //(float) trap_BotChatLength(bs->cs) * 30 / cpm;
}

/// One block of BotChatTest: every initial chat of the type, with the
/// variables `vars` computes (called again for each chat, as the C
/// evaluates its arguments again), entered to everyone. The variables are
/// those before the C call's NULL.
fn chat_test(bs: usize, type_: &CStr, vars: &mut dyn FnMut(&mut Game) -> Vec<CString>, g: &mut Game) {
    let num = trap_BotNumInitialChats(g.bs(bs).cs, type_);
    for _ in 0..num.max(0) {
        let v = vars(g);
        let refs: Vec<&CStr> = v.iter().map(|c| c.as_c_str()).collect();
        BotAI_BotInitialChat(bs, type_, &refs, g);
        trap_BotEnterChat(g.bs(bs).cs, 0, CHAT_ALL, g);
    }
}

/*
==================
BotChatTest
==================
*/
pub fn BotChatTest(bs: usize, g: &mut Game) {
    let mut name = [0 as c_char; 32];
    let weap: &CStr;
    let iv = c"[invalid var]";

    chat_test(
        bs,
        c"game_enter",
        &mut |g: &mut Game| {
            let a4 = BotMapTitle(g);
            let a1 = BotRandomOpponentName(bs, g);
            EasyClientName(g.bs(bs).client, &mut name);
            let a0 = cstr(&name).to_owned();
            vec![a0, a1, iv.to_owned(), iv.to_owned(), a4]
        },
        g,
    );
    chat_test(
        bs,
        c"game_exit",
        &mut |g: &mut Game| {
            let a4 = BotMapTitle(g);
            let a1 = BotRandomOpponentName(bs, g);
            EasyClientName(g.bs(bs).client, &mut name);
            let a0 = cstr(&name).to_owned();
            vec![a0, a1, iv.to_owned(), iv.to_owned(), a4]
        },
        g,
    );
    chat_test(
        bs,
        c"level_start",
        &mut |g: &mut Game| {
            EasyClientName(g.bs(bs).client, &mut name);
            vec![cstr(&name).to_owned()]
        },
        g,
    );
    for t in [c"level_end_victory", c"level_end_lose", c"level_end"] {
        chat_test(
            bs,
            t,
            &mut |g: &mut Game| {
                let a4 = BotMapTitle(g);
                let a3 = BotLastClientInRankings(g);
                let a2 = BotFirstClientInRankings(g);
                let a1 = BotRandomOpponentName(bs, g);
                EasyClientName(g.bs(bs).client, &mut name);
                let a0 = cstr(&name).to_owned();
                vec![a0, a1, a2, a3, a4]
            },
            g,
        );
    }
    EasyClientName(g.bs(bs).lastkilledby, &mut name);
    for t in [
        c"death_drown",
        c"death_slime",
        c"death_lava",
        c"death_cratered",
        c"death_suicide",
        c"death_telefrag",
    ] {
        chat_test(bs, t, &mut |_g: &mut Game| vec![cstr(&name).to_owned()], g);
    }
    for t in [c"death_gauntlet", c"death_rail", c"death_bfg", c"death_insult", c"death_praise"] {
        chat_test(
            bs,
            t,
            &mut |g: &mut Game| {
                vec![cstr(&name).to_owned(), BotWeaponNameForMeansOfDeath(g.bs(bs).botdeathtype).to_owned()]
            },
            g,
        );
    }
    //
    EasyClientName(g.bs(bs).lastkilledplayer, &mut name);
    //
    for t in [
        c"kill_gauntlet",
        c"kill_rail",
        c"kill_telefrag",
        c"kill_insult",
        c"kill_praise",
        c"enemy_suicide",
    ] {
        chat_test(bs, t, &mut |_g: &mut Game| vec![cstr(&name).to_owned()], g);
    }
    let lasthurt_client = { let c = g.bs(bs).client; gclient(g, c) }.lasthurt_client;
    ClientName(lasthurt_client, &mut name);
    weap = BotWeaponNameForMeansOfDeath(lasthurt_client);
    for t in [c"hit_talking", c"hit_nodeath", c"hit_nokill"] {
        chat_test(bs, t, &mut |_g: &mut Game| vec![cstr(&name).to_owned(), weap.to_owned()], g);
    }
    //
    if g.bs(bs).lastkilledplayer == g.bs(bs).client {
        let opponent = BotRandomOpponentName(bs, g);
        Q_strncpyz(&mut name, &opponent);
    } else {
        EasyClientName(g.bs(bs).lastkilledplayer, &mut name);
    }
    //
    for t in [c"random_misc", c"random_insult"] {
        chat_test(
            bs,
            t,
            &mut |g: &mut Game| {
                let a5 = BotRandomWeaponName();
                let a4 = BotMapTitle(g);
                let a0 = BotRandomOpponentName(bs, g);
                vec![a0, cstr(&name).to_owned(), iv.to_owned(), iv.to_owned(), a4, a5.to_owned()]
            },
            g,
        );
    }
}
