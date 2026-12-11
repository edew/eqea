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

const TIME_BETWEENCHATTING: f32 = 25.0;

/// a string literal for the `char *` arguments
macro_rules! s {
    ($s:literal) => {
        c!($s) as *mut c_char
    };
}

/*
==================
BotNumActivePlayers
==================
*/
pub unsafe fn BotNumActivePlayers(g: &mut Game) -> c_int {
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
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            continue;
        }
        //skip spectators
        if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_SPECTATOR {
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
pub unsafe fn BotIsFirstInRankings(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let score: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    let mut ps: playerState_t = core::mem::zeroed();

    if g.ai.BotIsFirstInRankings_maxclients == 0 {
        g.ai.BotIsFirstInRankings_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    score = (*bs).cur_ps.persistant[PERS_SCORE as usize];
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.BotIsFirstInRankings_maxclients {
            break;
        }
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            continue;
        }
        //skip spectators
        if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_SPECTATOR {
            continue;
        }
        //
        BotAI_GetClientState(i, &mut ps);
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
pub unsafe fn BotIsLastInRankings(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let score: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    let mut ps: playerState_t = core::mem::zeroed();

    if g.ai.BotIsLastInRankings_maxclients == 0 {
        g.ai.BotIsLastInRankings_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    score = (*bs).cur_ps.persistant[PERS_SCORE as usize];
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.BotIsLastInRankings_maxclients {
            break;
        }
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            continue;
        }
        //skip spectators
        if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_SPECTATOR {
            continue;
        }
        //
        BotAI_GetClientState(i, &mut ps);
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
pub unsafe fn BotFirstClientInRankings(g: &mut Game) -> *mut c_char {
    let mut bestscore: c_int;
    let mut bestclient: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    let mut ps: playerState_t = core::mem::zeroed();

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
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            continue;
        }
        //skip spectators
        if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_SPECTATOR {
            continue;
        }
        //
        BotAI_GetClientState(i, &mut ps);
        if ps.persistant[PERS_SCORE as usize] > bestscore {
            bestscore = ps.persistant[PERS_SCORE as usize];
            bestclient = i;
        }
    }
    EasyClientName(bestclient, addr_of_mut!(g.ai.BotFirstClientInRankings_name) as *mut c_char, 32);
    addr_of_mut!(g.ai.BotFirstClientInRankings_name) as *mut c_char
}

/*
==================
BotLastClientInRankings
==================
*/
pub unsafe fn BotLastClientInRankings(g: &mut Game) -> *mut c_char {
    let mut worstscore: c_int;
    let mut bestclient: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    let mut ps: playerState_t = core::mem::zeroed();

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
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            continue;
        }
        //skip spectators
        if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_SPECTATOR {
            continue;
        }
        //
        BotAI_GetClientState(i, &mut ps);
        if ps.persistant[PERS_SCORE as usize] < worstscore {
            worstscore = ps.persistant[PERS_SCORE as usize];
            bestclient = i;
        }
    }
    EasyClientName(bestclient, addr_of_mut!(g.ai.BotLastClientInRankings_name) as *mut c_char, 32);
    addr_of_mut!(g.ai.BotLastClientInRankings_name) as *mut c_char
}

/*
==================
BotRandomOpponentName
==================
*/
pub unsafe fn BotRandomOpponentName(bs: *mut bot_state_t, g: &mut Game) -> *mut c_char {
    let mut count: c_int;
    let mut buf = [0 as c_char; MAX_INFO_STRING as usize];
    let mut opponents = [0 as c_int; MAX_CLIENTS as usize];
    let mut numopponents: c_int;
    let name_p = addr_of_mut!(g.ai.BotRandomOpponentName_name) as *mut c_char;

    if g.ai.BotRandomOpponentName_maxclients == 0 {
        g.ai.BotRandomOpponentName_maxclients = trap_Cvar_VariableIntegerValue(c"sv_maxclients");
    }

    numopponents = 0;
    opponents[0] = 0;
    for i in 0..MAX_CLIENTS {
        if i >= g.ai.BotRandomOpponentName_maxclients {
            break;
        }
        if i == (*bs).client {
            continue;
        }
        //
        trap_GetConfigstring(CS_PLAYERS + i, &mut buf);
        //if no config string or no name
        if strlen(buf.as_ptr()) == 0 || strlen(Info_ValueForKey(buf.as_ptr(), c!("n"))) == 0 {
            continue;
        }
        //skip spectators
        if atoi(Info_ValueForKey(buf.as_ptr(), c!("t"))) == TEAM_SPECTATOR {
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
            EasyClientName(opponents[i], name_p, 32);
            return name_p;
        }
    }
    EasyClientName(opponents[0], name_p, 32);
    name_p
}

/*
==================
BotMapTitle
==================
*/
pub unsafe fn BotMapTitle(g: &mut Game) -> *mut c_char {
    let mut info = [0 as c_char; 1024];
    let mapname_p = addr_of_mut!(g.ai.BotMapTitle_mapname) as *mut c_char;

    trap_GetServerinfo(&mut info);

    strncpy(mapname_p, Info_ValueForKey(info.as_ptr(), c!("mapname")), 128 - 1);
    *mapname_p.add(128 - 1) = 0;

    mapname_p
}

/*
==================
BotWeaponNameForMeansOfDeath
==================
*/
pub unsafe extern "C-unwind" fn BotWeaponNameForMeansOfDeath(mod_: c_int) -> *mut c_char {
    match mod_ {
        MOD_SHOTGUN => s!("Shotgun"),
        MOD_GAUNTLET => s!("Gauntlet"),
        MOD_MACHINEGUN => s!("Machinegun"),
        MOD_GRENADE | MOD_GRENADE_SPLASH => s!("Grenade Launcher"),
        MOD_ROCKET | MOD_ROCKET_SPLASH => s!("Rocket Launcher"),
        MOD_PLASMA | MOD_PLASMA_SPLASH => s!("Plasmagun"),
        MOD_RAILGUN => s!("Railgun"),
        MOD_LIGHTNING => s!("Lightning Gun"),
        MOD_BFG | MOD_BFG_SPLASH => s!("BFG10K"),
        #[cfg(missionpack)]
        MOD_NAIL => s!("Nailgun"),
        #[cfg(missionpack)]
        MOD_CHAINGUN => s!("Chaingun"),
        #[cfg(missionpack)]
        MOD_PROXIMITY_MINE => s!("Proximity Launcher"),
        #[cfg(missionpack)]
        MOD_KAMIKAZE => s!("Kamikaze"),
        #[cfg(missionpack)]
        MOD_JUICED => s!("Prox mine"),
        MOD_GRAPPLE => s!("Grapple"),
        _ => s!("[unknown weapon]"),
    }
}

/*
==================
BotRandomWeaponName
==================
*/
pub unsafe extern "C-unwind" fn BotRandomWeaponName() -> *mut c_char {
    let rnd: c_int;

    #[cfg(missionpack)]
    {
        rnd = c_dtoi(random() as f64 * 11.9);
    }
    #[cfg(not(missionpack))]
    {
        rnd = c_dtoi(random() as f64 * 8.9);
    }
    match rnd {
        0 => s!("Gauntlet"),
        1 => s!("Shotgun"),
        2 => s!("Machinegun"),
        3 => s!("Grenade Launcher"),
        4 => s!("Rocket Launcher"),
        5 => s!("Plasmagun"),
        6 => s!("Railgun"),
        7 => s!("Lightning Gun"),
        #[cfg(missionpack)]
        8 => s!("Nailgun"),
        #[cfg(missionpack)]
        9 => s!("Chaingun"),
        #[cfg(missionpack)]
        10 => s!("Proximity Launcher"),
        _ => s!("BFG10K"),
    }
}

/*
==================
BotVisibleEnemies
==================
*/
pub unsafe fn BotVisibleEnemies(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut vis: f32;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    for i in 0..MAX_CLIENTS {
        if i == (*bs).client {
            continue;
        }
        //
        BotEntityInfo(i, &mut entinfo);
        //
        if entinfo.valid == 0 {
            continue;
        }
        //if the enemy isn't dead and the enemy isn't the bot self
        if EntityIsDead(&mut entinfo) != 0 || entinfo.number == (*bs).entitynum {
            continue;
        }
        //if the enemy is invisible and not shooting
        if EntityIsInvisible(&mut entinfo) != 0 && EntityIsShooting(&mut entinfo) == 0 {
            continue;
        }
        //if on the same team
        if BotSameTeam(bs, i, g) != 0 {
            continue;
        }
        //check if the enemy is visible
        vis = BotEntityVisible((*bs).entitynum, (*bs).eye.as_mut_ptr(), (*bs).viewangles.as_mut_ptr(), 360.0, i);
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
pub unsafe extern "C-unwind" fn BotValidChatPosition(bs: *mut bot_state_t) -> c_int {
    let mut point: vec3_t = [0.0; 3];
    let mut start: vec3_t = [0.0; 3];
    let mut end: vec3_t = [0.0; 3];
    let mut mins: vec3_t = [0.0; 3];
    let mut maxs: vec3_t = [0.0; 3];
    let mut trace: bsp_trace_t = core::mem::zeroed();

    //if the bot is dead all positions are valid
    if BotIsDead(bs) != 0 {
        return qtrue as c_int;
    }
    //never start chatting with a powerup
    if (*bs).inventory[INVENTORY_QUAD as usize] != 0
        || (*bs).inventory[INVENTORY_HASTE as usize] != 0
        || (*bs).inventory[INVENTORY_INVISIBILITY as usize] != 0
        || (*bs).inventory[INVENTORY_REGEN as usize] != 0
        || (*bs).inventory[INVENTORY_FLIGHT as usize] != 0
    {
        return qfalse as c_int;
    }
    //must be on the ground
    //if (bs->cur_ps.groundEntityNum != ENTITYNUM_NONE) return qfalse as c_int;
    //do not chat if in lava or slime
    VectorCopy((*bs).origin.as_ptr(), point.as_mut_ptr());
    point[2] -= 24.0;
    if trap_PointContents(&point, (*bs).entitynum) & (CONTENTS_LAVA | CONTENTS_SLIME) != 0 {
        return qfalse as c_int;
    }
    //do not chat if under water
    VectorCopy((*bs).origin.as_ptr(), point.as_mut_ptr());
    point[2] += 32.0;
    if trap_PointContents(&point, (*bs).entitynum) & MASK_WATER != 0 {
        return qfalse as c_int;
    }
    //must be standing on the world entity
    VectorCopy((*bs).origin.as_ptr(), start.as_mut_ptr());
    VectorCopy((*bs).origin.as_ptr(), end.as_mut_ptr());
    start[2] += 1.0;
    end[2] -= 10.0;
    trap_AAS_PresenceTypeBoundingBox(PRESENCE_CROUCH, &mut mins, &mut maxs);
    BotAI_Trace(
        &mut trace,
        start.as_mut_ptr(),
        mins.as_mut_ptr(),
        maxs.as_mut_ptr(),
        end.as_mut_ptr(),
        (*bs).client,
        MASK_SOLID,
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
pub unsafe fn BotChat_EnterGame(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if (*bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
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
    rnd = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_ENTEREXITGAME, 0.0, 1.0);
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd {
            return qfalse as c_int;
        }
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    if BotValidChatPosition(bs) == 0 {
        return qfalse as c_int;
    }
    let a4 = BotMapTitle(g);
    let a1 = BotRandomOpponentName(bs, g);
    let a0 = EasyClientName((*bs).client, name.as_mut_ptr(), 32);
    botai_initial_chat!(
        g,
        bs,
        s!("game_enter"),
        a0,                  // 0
        a1,                  // 1
        s!("[invalid var]"), // 2
        s!("[invalid var]"), // 3
        a4,                  // 4
        null_mut::<c_char>(),
    );
    (*bs).lastchat_time = FloatTime(g);
    (*bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_ExitGame
==================
*/
pub unsafe fn BotChat_ExitGame(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if (*bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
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
    rnd = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_ENTEREXITGAME, 0.0, 1.0);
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
    let a0 = EasyClientName((*bs).client, name.as_mut_ptr(), 32);
    botai_initial_chat!(
        g,
        bs,
        s!("game_exit"),
        a0,                  // 0
        a1,                  // 1
        s!("[invalid var]"), // 2
        s!("[invalid var]"), // 3
        a4,                  // 4
        null_mut::<c_char>(),
    );
    (*bs).lastchat_time = FloatTime(g);
    (*bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_StartLevel
==================
*/
pub unsafe fn BotChat_StartLevel(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if BotIsObserver(bs) != 0 {
        return qfalse as c_int;
    }
    if (*bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    //don't chat in teamplay
    if TeamPlayIsOn(g) != 0 {
        trap_EA_Command((*bs).client, cs(s!("vtaunt")));
        return qfalse as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_STARTENDLEVEL, 0.0, 1.0);
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd {
            return qfalse as c_int;
        }
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    let a0 = EasyClientName((*bs).client, name.as_mut_ptr(), 32);
    botai_initial_chat!(
        g,
        bs,
        s!("level_start"),
        a0, // 0
        null_mut::<c_char>(),
    );
    (*bs).lastchat_time = FloatTime(g);
    (*bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_EndLevel
==================
*/
pub unsafe fn BotChat_EndLevel(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if BotIsObserver(bs) != 0 {
        return qfalse as c_int;
    }
    if (*bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    // teamplay
    if TeamPlayIsOn(g) != 0 {
        if BotIsFirstInRankings(bs, g) != 0 {
            trap_EA_Command((*bs).client, cs(s!("vtaunt")));
        }
        return qtrue as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_STARTENDLEVEL, 0.0, 1.0);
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
        let a0 = EasyClientName((*bs).client, name.as_mut_ptr(), 32);
        botai_initial_chat!(
            g,
            bs,
            s!("level_end_victory"),
            a0,                  // 0
            a1,                  // 1
            s!("[invalid var]"), // 2
            a3,                  // 3
            a4,                  // 4
            null_mut::<c_char>(),
        );
    } else if BotIsLastInRankings(bs, g) != 0 {
        let a4 = BotMapTitle(g);
        let a2 = BotFirstClientInRankings(g);
        let a1 = BotRandomOpponentName(bs, g);
        let a0 = EasyClientName((*bs).client, name.as_mut_ptr(), 32);
        botai_initial_chat!(
            g,
            bs,
            s!("level_end_lose"),
            a0,                  // 0
            a1,                  // 1
            a2,                  // 2
            s!("[invalid var]"), // 3
            a4,                  // 4
            null_mut::<c_char>(),
        );
    } else {
        let a4 = BotMapTitle(g);
        let a3 = BotLastClientInRankings(g);
        let a2 = BotFirstClientInRankings(g);
        let a1 = BotRandomOpponentName(bs, g);
        let a0 = EasyClientName((*bs).client, name.as_mut_ptr(), 32);
        botai_initial_chat!(
            g,
            bs,
            s!("level_end"),
            a0, // 0
            a1, // 1
            a2, // 2
            a3, // 3
            a4, // 4
            null_mut::<c_char>(),
        );
    }
    (*bs).lastchat_time = FloatTime(g);
    (*bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/// MISSIONPACK's extra case in BotChat_Death and BotChat_Kill:
/// `bs->botdeathtype == MOD_KAMIKAZE && trap_BotNumInitialChats(bs->cs, type)`
#[cfg(missionpack)]
unsafe fn kamikaze_chat(bs: *mut bot_state_t, type_: *mut c_char) -> bool {
    (*bs).botdeathtype == MOD_KAMIKAZE && trap_BotNumInitialChats((*bs).cs, cs(type_)) != 0
}
#[cfg(not(missionpack))]
unsafe fn kamikaze_chat(_bs: *mut bot_state_t, _type: *mut c_char) -> bool {
    false
}

/*
==================
BotChat_Death
==================
*/
pub unsafe fn BotChat_Death(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if (*bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_DEATH, 0.0, 1.0);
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
    if (*bs).lastkilledby >= 0 && (*bs).lastkilledby < MAX_CLIENTS {
        EasyClientName((*bs).lastkilledby, name.as_mut_ptr(), 32);
    } else {
        strcpy(name.as_mut_ptr(), c!("[world]"));
    }
    let name_p = name.as_mut_ptr();
    //
    if TeamPlayIsOn(g) != 0 && BotSameTeam(bs, (*bs).lastkilledby, g) != 0 {
        if (*bs).lastkilledby == (*bs).client {
            return qfalse as c_int;
        }
        botai_initial_chat!(g, bs, s!("death_teammate"), name_p, null_mut::<c_char>());
        (*bs).chatto = CHAT_TEAM;
    } else {
        //teamplay
        if TeamPlayIsOn(g) != 0 {
            trap_EA_Command((*bs).client, cs(s!("vtaunt")));
            return qtrue as c_int;
        }
        //
        if (*bs).botdeathtype == MOD_WATER {
            botai_initial_chat!(g, bs, s!("death_drown"), BotRandomOpponentName(bs, g), null_mut::<c_char>());
        } else if (*bs).botdeathtype == MOD_SLIME {
            botai_initial_chat!(g, bs, s!("death_slime"), BotRandomOpponentName(bs, g), null_mut::<c_char>());
        } else if (*bs).botdeathtype == MOD_LAVA {
            botai_initial_chat!(g, bs, s!("death_lava"), BotRandomOpponentName(bs, g), null_mut::<c_char>());
        } else if (*bs).botdeathtype == MOD_FALLING {
            botai_initial_chat!(g, bs, s!("death_cratered"), BotRandomOpponentName(bs, g), null_mut::<c_char>());
        } else if (*bs).botsuicide != 0 //all other suicides by own weapon
            || (*bs).botdeathtype == MOD_CRUSH
            || (*bs).botdeathtype == MOD_SUICIDE
            || (*bs).botdeathtype == MOD_TARGET_LASER
            || (*bs).botdeathtype == MOD_TRIGGER_HURT
            || (*bs).botdeathtype == MOD_UNKNOWN
        {
            botai_initial_chat!(g, bs, s!("death_suicide"), BotRandomOpponentName(bs, g), null_mut::<c_char>());
        } else if (*bs).botdeathtype == MOD_TELEFRAG {
            botai_initial_chat!(g, bs, s!("death_telefrag"), name_p, null_mut::<c_char>());
        } else if kamikaze_chat(bs, s!("death_kamikaze")) {
            botai_initial_chat!(g, bs, s!("death_kamikaze"), name_p, null_mut::<c_char>());
        } else if ((*bs).botdeathtype == MOD_GAUNTLET
            || (*bs).botdeathtype == MOD_RAILGUN
            || (*bs).botdeathtype == MOD_BFG
            || (*bs).botdeathtype == MOD_BFG_SPLASH)
            && (random() as f64) < 0.5
        {
            if (*bs).botdeathtype == MOD_GAUNTLET {
                botai_initial_chat!(
                    g,
                    bs,
                    s!("death_gauntlet"),
                    name_p,                                           // 0
                    BotWeaponNameForMeansOfDeath((*bs).botdeathtype), // 1
                    null_mut::<c_char>(),
                );
            } else if (*bs).botdeathtype == MOD_RAILGUN {
                botai_initial_chat!(
                    g,
                    bs,
                    s!("death_rail"),
                    name_p,                                           // 0
                    BotWeaponNameForMeansOfDeath((*bs).botdeathtype), // 1
                    null_mut::<c_char>(),
                );
            } else {
                botai_initial_chat!(
                    g,
                    bs,
                    s!("death_bfg"),
                    name_p,                                           // 0
                    BotWeaponNameForMeansOfDeath((*bs).botdeathtype), // 1
                    null_mut::<c_char>(),
                );
            }
        }
        //choose between insult and praise
        else if random() < trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_INSULT, 0.0, 1.0) {
            botai_initial_chat!(
                g,
                bs,
                s!("death_insult"),
                name_p,                                           // 0
                BotWeaponNameForMeansOfDeath((*bs).botdeathtype), // 1
                null_mut::<c_char>(),
            );
        } else {
            botai_initial_chat!(
                g,
                bs,
                s!("death_praise"),
                name_p,                                           // 0
                BotWeaponNameForMeansOfDeath((*bs).botdeathtype), // 1
                null_mut::<c_char>(),
            );
        }
        (*bs).chatto = CHAT_ALL;
    }
    (*bs).lastchat_time = FloatTime(g);
    qtrue as c_int
}

/*
==================
BotChat_Kill
==================
*/
pub unsafe fn BotChat_Kill(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if (*bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_KILL, 0.0, 1.0);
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
    if (*bs).lastkilledplayer == (*bs).client {
        return qfalse as c_int;
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    if BotValidChatPosition(bs) == 0 {
        return qfalse as c_int;
    }
    //
    if BotVisibleEnemies(bs, g) != 0 {
        return qfalse as c_int;
    }
    //
    EasyClientName((*bs).lastkilledplayer, name.as_mut_ptr(), 32);
    let name_p = name.as_mut_ptr();
    //
    (*bs).chatto = CHAT_ALL;
    if TeamPlayIsOn(g) != 0 && BotSameTeam(bs, (*bs).lastkilledplayer, g) != 0 {
        botai_initial_chat!(g, bs, s!("kill_teammate"), name_p, null_mut::<c_char>());
        (*bs).chatto = CHAT_TEAM;
    } else {
        //don't chat in teamplay
        if TeamPlayIsOn(g) != 0 {
            trap_EA_Command((*bs).client, cs(s!("vtaunt")));
            return qfalse as c_int; // don't wait
        }
        //
        if (*bs).enemydeathtype == MOD_GAUNTLET {
            botai_initial_chat!(g, bs, s!("kill_gauntlet"), name_p, null_mut::<c_char>());
        } else if (*bs).enemydeathtype == MOD_RAILGUN {
            botai_initial_chat!(g, bs, s!("kill_rail"), name_p, null_mut::<c_char>());
        } else if (*bs).enemydeathtype == MOD_TELEFRAG {
            botai_initial_chat!(g, bs, s!("kill_telefrag"), name_p, null_mut::<c_char>());
        } else if kamikaze_chat(bs, s!("kill_kamikaze")) {
            botai_initial_chat!(g, bs, s!("kill_kamikaze"), name_p, null_mut::<c_char>());
        }
        //choose between insult and praise
        else if random() < trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_INSULT, 0.0, 1.0) {
            botai_initial_chat!(g, bs, s!("kill_insult"), name_p, null_mut::<c_char>());
        } else {
            botai_initial_chat!(g, bs, s!("kill_praise"), name_p, null_mut::<c_char>());
        }
    }
    (*bs).lastchat_time = FloatTime(g);
    qtrue as c_int
}

/*
==================
BotChat_EnemySuicide
==================
*/
pub unsafe fn BotChat_EnemySuicide(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if (*bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    //
    rnd = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_KILL, 0.0, 1.0);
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
    if BotValidChatPosition(bs) == 0 {
        return qfalse as c_int;
    }
    //
    if BotVisibleEnemies(bs, g) != 0 {
        return qfalse as c_int;
    }
    //
    if (*bs).enemy >= 0 {
        EasyClientName((*bs).enemy, name.as_mut_ptr(), 32);
    } else {
        strcpy(name.as_mut_ptr(), c!(""));
    }
    botai_initial_chat!(g, bs, s!("enemy_suicide"), name.as_mut_ptr(), null_mut::<c_char>());
    (*bs).lastchat_time = FloatTime(g);
    (*bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_HitTalking
==================
*/
pub unsafe fn BotChat_HitTalking(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let weap: *mut c_char;
    let lasthurt_client: c_int;
    let rnd: f32;

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if (*bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    lasthurt_client = (*(*g_entity((*bs).client as usize)).client).lasthurt_client;
    if lasthurt_client == 0 {
        return qfalse as c_int;
    }
    if lasthurt_client == (*bs).client {
        return qfalse as c_int;
    }
    //
    if lasthurt_client < 0 || lasthurt_client >= MAX_CLIENTS {
        return qfalse as c_int;
    }
    //
    rnd = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_HITTALKING, 0.0, 1.0);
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
        if random() as f64 > rnd as f64 * 0.5 {
            return qfalse as c_int;
        }
    }
    if BotValidChatPosition(bs) == 0 {
        return qfalse as c_int;
    }
    //
    ClientName((*(*g_entity((*bs).client as usize)).client).lasthurt_client, name.as_mut_ptr(), name.len() as c_int);
    weap = BotWeaponNameForMeansOfDeath((*(*g_entity((*bs).client as usize)).client).lasthurt_client);
    //
    botai_initial_chat!(g, bs, s!("hit_talking"), name.as_mut_ptr(), weap, null_mut::<c_char>());
    (*bs).lastchat_time = FloatTime(g);
    (*bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_HitNoDeath
==================
*/
pub unsafe fn BotChat_HitNoDeath(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let weap: *mut c_char;
    let rnd: f32;
    let lasthurt_client: c_int;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    lasthurt_client = (*(*g_entity((*bs).client as usize)).client).lasthurt_client;
    if lasthurt_client == 0 {
        return qfalse as c_int;
    }
    if lasthurt_client == (*bs).client {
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
    if (*bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_HITNODEATH, 0.0, 1.0);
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
        if random() as f64 > rnd as f64 * 0.5 {
            return qfalse as c_int;
        }
    }
    if BotValidChatPosition(bs) == 0 {
        return qfalse as c_int;
    }
    //
    if BotVisibleEnemies(bs, g) != 0 {
        return qfalse as c_int;
    }
    //
    BotEntityInfo((*bs).enemy, &mut entinfo);
    if EntityIsShooting(&mut entinfo) != 0 {
        return qfalse as c_int;
    }
    //
    ClientName(lasthurt_client, name.as_mut_ptr(), name.len() as c_int);
    weap = BotWeaponNameForMeansOfDeath((*(*g_entity((*bs).client as usize)).client).lasthurt_mod);
    //
    botai_initial_chat!(g, bs, s!("hit_nodeath"), name.as_mut_ptr(), weap, null_mut::<c_char>());
    (*bs).lastchat_time = FloatTime(g);
    (*bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_HitNoKill
==================
*/
pub unsafe fn BotChat_HitNoKill(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let mut name = [0 as c_char; 32];
    let weap: *mut c_char;
    let rnd: f32;
    let mut entinfo: aas_entityinfo_t = core::mem::zeroed();

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if (*bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    rnd = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_HITNOKILL, 0.0, 1.0);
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
        if random() as f64 > rnd as f64 * 0.5 {
            return qfalse as c_int;
        }
    }
    if BotValidChatPosition(bs) == 0 {
        return qfalse as c_int;
    }
    //
    if BotVisibleEnemies(bs, g) != 0 {
        return qfalse as c_int;
    }
    //
    BotEntityInfo((*bs).enemy, &mut entinfo);
    if EntityIsShooting(&mut entinfo) != 0 {
        return qfalse as c_int;
    }
    //
    ClientName((*bs).enemy, name.as_mut_ptr(), name.len() as c_int);
    weap = BotWeaponNameForMeansOfDeath((*(*g_entity((*bs).enemy as usize)).client).lasthurt_mod);
    //
    botai_initial_chat!(g, bs, s!("hit_nokill"), name.as_mut_ptr(), weap, null_mut::<c_char>());
    (*bs).lastchat_time = FloatTime(g);
    (*bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChat_Random
==================
*/
pub unsafe fn BotChat_Random(bs: *mut bot_state_t, g: &mut Game) -> c_int {
    let rnd: f32;
    let mut name = [0 as c_char; 32];

    if g.cv.bot_nochat.integer != 0 {
        return qfalse as c_int;
    }
    if BotIsObserver(bs) != 0 {
        return qfalse as c_int;
    }
    if (*bs).lastchat_time > FloatTime(g) - TIME_BETWEENCHATTING {
        return qfalse as c_int;
    }
    // don't chat in tournament mode
    if g.ai.gametype == GT_TOURNAMENT {
        return qfalse as c_int;
    }
    //don't chat when doing something important :)
    if (*bs).ltgtype == LTG_TEAMHELP || (*bs).ltgtype == LTG_TEAMACCOMPANY || (*bs).ltgtype == LTG_RUSHBASE {
        return qfalse as c_int;
    }
    //
    rnd = trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_RANDOM, 0.0, 1.0);
    if random() as f64 > (*bs).thinktime as f64 * 0.1 {
        return qfalse as c_int;
    }
    if g.cv.bot_fastchat.integer == 0 {
        if random() > rnd {
            return qfalse as c_int;
        }
        if random() as f64 > 0.25 {
            return qfalse as c_int;
        }
    }
    if BotNumActivePlayers(g) <= 1 {
        return qfalse as c_int;
    }
    //
    if BotValidChatPosition(bs) == 0 {
        return qfalse as c_int;
    }
    //
    if BotVisibleEnemies(bs, g) != 0 {
        return qfalse as c_int;
    }
    //
    if (*bs).lastkilledplayer == (*bs).client {
        strcpy(name.as_mut_ptr(), BotRandomOpponentName(bs, g));
    } else {
        EasyClientName((*bs).lastkilledplayer, name.as_mut_ptr(), name.len() as c_int);
    }
    if TeamPlayIsOn(g) != 0 {
        trap_EA_Command((*bs).client, cs(s!("vtaunt")));
        return qfalse as c_int; // don't wait
    }
    //
    if random() < trap_Characteristic_BFloat((*bs).character, CHARACTERISTIC_CHAT_MISC, 0.0, 1.0) {
        let a5 = BotRandomWeaponName();
        let a4 = BotMapTitle(g);
        let a0 = BotRandomOpponentName(bs, g);
        botai_initial_chat!(
            g,
            bs,
            s!("random_misc"),
            a0,                  // 0
            name.as_mut_ptr(),   // 1
            s!("[invalid var]"), // 2
            s!("[invalid var]"), // 3
            a4,                  // 4
            a5,                  // 5
            null_mut::<c_char>(),
        );
    } else {
        let a5 = BotRandomWeaponName();
        let a4 = BotMapTitle(g);
        let a0 = BotRandomOpponentName(bs, g);
        botai_initial_chat!(
            g,
            bs,
            s!("random_insult"),
            a0,                  // 0
            name.as_mut_ptr(),   // 1
            s!("[invalid var]"), // 2
            s!("[invalid var]"), // 3
            a4,                  // 4
            a5,                  // 5
            null_mut::<c_char>(),
        );
    }
    (*bs).lastchat_time = FloatTime(g);
    (*bs).chatto = CHAT_ALL;
    qtrue as c_int
}

/*
==================
BotChatTime
==================
*/
pub unsafe extern "C-unwind" fn BotChatTime(bs: *mut bot_state_t) -> f32 {
    let _cpm: c_int;

    _cpm = trap_Characteristic_BInteger((*bs).character, CHARACTERISTIC_CHAT_CPM, 1, 4000);

    2.0 //(float) trap_BotChatLength(bs->cs) * 30 / cpm;
}

/// One block of BotChatTest: every initial chat of the type, with the
/// variables `vars` computes (called again for each chat, as the C
/// evaluates its arguments again), entered to everyone.
unsafe fn chat_test(
    bs: *mut bot_state_t,
    type_: *mut c_char,
    vars: &mut dyn FnMut(&mut Game) -> [*mut c_char; 7],
    g: &mut Game,
) {
    let num = trap_BotNumInitialChats((*bs).cs, cs(type_));
    for _ in 0..num.max(0) {
        let v = vars(g);
        botai_initial_chat!(g, bs, type_, v[0], v[1], v[2], v[3], v[4], v[5], v[6]);
        trap_BotEnterChat((*bs).cs, 0, CHAT_ALL);
    }
}

/*
==================
BotChatTest
==================
*/
pub unsafe fn BotChatTest(bs: *mut bot_state_t, g: &mut Game) {
    let mut name = [0 as c_char; 32];
    let weap: *mut c_char;
    let name_p = name.as_mut_ptr();
    let n = null_mut::<c_char>();
    let iv = s!("[invalid var]");

    chat_test(
        bs,
        s!("game_enter"),
        &mut |g: &mut Game| {
            let a4 = BotMapTitle(g);
            let a1 = BotRandomOpponentName(bs, g);
            let a0 = EasyClientName((*bs).client, name_p, 32);
            [a0, a1, iv, iv, a4, n, n]
        },
        g,
    );
    chat_test(
        bs,
        s!("game_exit"),
        &mut |g: &mut Game| {
            let a4 = BotMapTitle(g);
            let a1 = BotRandomOpponentName(bs, g);
            let a0 = EasyClientName((*bs).client, name_p, 32);
            [a0, a1, iv, iv, a4, n, n]
        },
        g,
    );
    chat_test(
        bs,
        s!("level_start"),
        &mut |_g: &mut Game| [EasyClientName((*bs).client, name_p, 32), n, n, n, n, n, n],
        g,
    );
    for t in [s!("level_end_victory"), s!("level_end_lose"), s!("level_end")] {
        chat_test(
            bs,
            t,
            &mut |g: &mut Game| {
                let a4 = BotMapTitle(g);
                let a3 = BotLastClientInRankings(g);
                let a2 = BotFirstClientInRankings(g);
                let a1 = BotRandomOpponentName(bs, g);
                let a0 = EasyClientName((*bs).client, name_p, 32);
                [a0, a1, a2, a3, a4, n, n]
            },
            g,
        );
    }
    EasyClientName((*bs).lastkilledby, name_p, 32);
    for t in [
        s!("death_drown"),
        s!("death_slime"),
        s!("death_lava"),
        s!("death_cratered"),
        s!("death_suicide"),
        s!("death_telefrag"),
    ] {
        chat_test(bs, t, &mut |_g: &mut Game| [name_p, n, n, n, n, n, n], g);
    }
    for t in [s!("death_gauntlet"), s!("death_rail"), s!("death_bfg"), s!("death_insult"), s!("death_praise")] {
        chat_test(
            bs,
            t,
            &mut |_g: &mut Game| [name_p, BotWeaponNameForMeansOfDeath((*bs).botdeathtype), n, n, n, n, n],
            g,
        );
    }
    //
    EasyClientName((*bs).lastkilledplayer, name_p, 32);
    //
    for t in [
        s!("kill_gauntlet"),
        s!("kill_rail"),
        s!("kill_telefrag"),
        s!("kill_insult"),
        s!("kill_praise"),
        s!("enemy_suicide"),
    ] {
        chat_test(bs, t, &mut |_g: &mut Game| [name_p, n, n, n, n, n, n], g);
    }
    ClientName((*(*g_entity((*bs).client as usize)).client).lasthurt_client, name_p, 32);
    weap = BotWeaponNameForMeansOfDeath((*(*g_entity((*bs).client as usize)).client).lasthurt_client);
    for t in [s!("hit_talking"), s!("hit_nodeath"), s!("hit_nokill")] {
        chat_test(bs, t, &mut |_g: &mut Game| [name_p, weap, n, n, n, n, n], g);
    }
    //
    if (*bs).lastkilledplayer == (*bs).client {
        strcpy(name_p, BotRandomOpponentName(bs, g));
    } else {
        EasyClientName((*bs).lastkilledplayer, name_p, 32);
    }
    //
    for t in [s!("random_misc"), s!("random_insult")] {
        chat_test(
            bs,
            t,
            &mut |g: &mut Game| {
                let a5 = BotRandomWeaponName();
                let a4 = BotMapTitle(g);
                let a0 = BotRandomOpponentName(bs, g);
                [a0, name_p, iv, iv, a4, a5, n]
            },
            g,
        );
    }
}
