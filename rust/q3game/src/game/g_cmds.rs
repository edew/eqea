//! g_cmds.c: the commands a client sends to the game (ClientCommand's
//! dispatch): chat and voice chat, team changes and following, votes, the
//! cheats, and the scoreboard message.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.
//!
//! Found in the C:
//! - SanitizeString skips two bytes after an escape (27), past the
//!   terminator when the string ends with one, and reads on beyond the
//!   string. Here a trailing escape ends the string.
//! - Cmd_GameCommand_f accepts `order == 7` (it checks `order >
//!   sizeof(gc_orders)/sizeof(char *)`) and reads gc_orders[7], one past
//!   the end. Here order 7 is refused like the other bad orders.
//! - G_Say (SAY_TELL, team games) reads `target->client->sess` without
//!   checking target->client; "gc <n>" with an entity that has no client
//!   dereferences NULL. Here such a target gets no location (and G_SayTo
//!   then refuses it, as it does in the C for non-team games).
//! - Cmd_CallTeamVote_f appends " " with strcat when arg2 may already be
//!   full (1023 chars), writing one byte past it. Here the space is only
//!   added when it fits.

use super::*;

// #include "../../ui/menudef.h"			// for the voice chats
const VOICECHAT_KILLINSULT: &CStr = c"kill_insult"; // I just killed you
const VOICECHAT_TAUNT: &CStr = c"taunt"; // I want to taunt you
const VOICECHAT_DEATHINSULT: &CStr = c"death_insult"; // you just killed me
const VOICECHAT_KILLGAUNTLET: &CStr = c"kill_gauntlet"; // I just killed you with the gauntlet
const VOICECHAT_PRAISE: &CStr = c"praise"; // you did something good

/*
==================
DeathmatchScoreboardMessage

==================
*/
pub fn DeathmatchScoreboardMessage(ent: EntNum, g: &mut Game) {
    let mut entry: [c_char; 1024] = [0; 1024];
    let mut string: [c_char; 1400] = [0; 1400];
    let mut stringlength: usize;
    let mut i: c_int;
    let mut j: usize;
    let numSorted: c_int;
    let scoreFlags: c_int;
    let mut accuracy: c_int;
    let mut perfect: c_int;

    // send the latest information on all clients
    string[0] = 0;
    stringlength = 0;
    scoreFlags = 0;

    numSorted = g.level.numConnectedClients;

    i = 0;
    while i < numSorted {
        let ping: c_int;

        let sorted = g.level.sortedClients[i as usize];
        let cl = &g.clients[sorted as usize];

        if cl.pers.connected == CON_CONNECTING {
            ping = -1;
        } else {
            ping = if cl.ps.ping < 999 { cl.ps.ping } else { 999 };
        }

        if cl.accuracy_shots != 0 {
            accuracy = cl.accuracy_hits.wrapping_mul(100).wrapping_div(cl.accuracy_shots);
        } else {
            accuracy = 0;
        }
        perfect = if cl.ps.persistant[PERS_RANK as usize] == 0 && cl.ps.persistant[PERS_KILLED as usize] == 0 {
            1
        } else {
            0
        };

        com_sprintf!(
            &mut entry,
            c" %i %i %i %i %i %i %i %i %i %i %i %i %i %i",
            sorted,
            cl.ps.persistant[PERS_SCORE as usize],
            ping,
            g.level.time.wrapping_sub(cl.pers.enterTime) / 60000,
            scoreFlags,
            g.ents[sorted as usize].s.powerups,
            accuracy,
            cl.ps.persistant[PERS_IMPRESSIVE_COUNT as usize],
            cl.ps.persistant[PERS_EXCELLENT_COUNT as usize],
            cl.ps.persistant[PERS_GAUNTLET_FRAG_COUNT as usize],
            cl.ps.persistant[PERS_DEFEND_COUNT as usize],
            cl.ps.persistant[PERS_ASSIST_COUNT as usize],
            perfect,
            cl.ps.persistant[PERS_CAPTURES as usize],
        );
        j = cstr(&entry).to_bytes().len();
        if stringlength + j > 1024 {
            break;
        }
        string[stringlength..stringlength + j].copy_from_slice(&entry[..j]);
        string[stringlength + j] = 0;
        stringlength += j;
        i += 1;
    }

    trap_SendServerCommand(
        ent as c_int,
        &va!(c"scores %i %i %i%s", i, g.level.teamScores[TEAM_RED as usize], g.level.teamScores[TEAM_BLUE as usize], string),
    );
}

/*
==================
Cmd_Score_f

Request current scoreboard information
==================
*/
pub fn Cmd_Score_f(ent: EntNum, g: &mut Game) {
    DeathmatchScoreboardMessage(ent, g);
}

/*
==================
CheatsOk
==================
*/
pub fn CheatsOk(ent: EntNum, g: &mut Game) -> qboolean {
    if g.cv.g_cheats.integer == 0 {
        trap_SendServerCommand(ent as c_int, c"print \"Cheats are not enabled on this server.\n\"");
        return qfalse;
    }
    if g.ents[ent].health <= 0 {
        trap_SendServerCommand(ent as c_int, c"print \"You must be alive to use this command.\n\"");
        return qfalse;
    }
    qtrue
}

/*
==================
ConcatArgs
==================
*/

pub fn ConcatArgs(start: c_int) -> CString {
    let mut i: c_int;
    let c: c_int;
    let mut tlen: c_int;
    let mut len: c_int;
    let mut arg: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];
    // the C's `line` buffer
    let mut line: Vec<u8> = Vec::new();

    len = 0;
    c = trap_Argc();
    i = start;
    while i < c {
        trap_Argv(i, &mut arg);
        let a_c = cstr(&arg);
        let a = a_c.to_bytes();
        tlen = a.len() as c_int;
        if len + tlen >= MAX_STRING_CHARS - 1 {
            break;
        }
        line.extend_from_slice(a);
        len += tlen;
        if i != c - 1 {
            line.push(b' ');
            len += 1;
        }
        i += 1;
    }

    CString::new(line).expect("trap_Argv strings have no NUL")
}

/*
==================
SanitizeString

Remove case and control characters
==================
*/
pub fn SanitizeString(in_: &CStr, out: &mut [c_char]) {
    let inb = chars(in_);
    let mut ip: usize = 0;
    let mut op: usize = 0;
    while ip < inb.len() {
        if inb[ip] == 27 {
            if ip + 1 >= inb.len() {
                // the C skips the terminator here (see the module comment)
                break;
            }
            ip += 2; // skip color code
            continue;
        }
        if inb[ip] < 32 {
            ip += 1;
            continue;
        }
        out[op] = (inb[ip] as u8).to_ascii_lowercase() as c_char;
        op += 1;
        ip += 1;
    }

    out[op] = 0;
}

/*
==================
ClientNumberFromString

Returns a player number for either a number or name string
Returns -1 if invalid
==================
*/
pub fn ClientNumberFromString(to: EntNum, s: &CStr, g: &mut Game) -> c_int {
    let mut idnum: c_int;
    let mut s2: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];
    let mut n2: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

    // numeric values are just slot numbers
    if matches!(s.to_bytes().first(), Some(b'0'..=b'9')) {
        idnum = atoi(s);
        if idnum < 0 || idnum >= g.level.maxclients {
            trap_SendServerCommand(to as c_int, &va!(c"print \"Bad client slot: %i\n\"", idnum));
            return -1;
        }

        if g.clients[idnum as usize].pers.connected != CON_CONNECTED {
            trap_SendServerCommand(to as c_int, &va!(c"print \"Client %i is not active\n\"", idnum));
            return -1;
        }
        return idnum;
    }

    // check for a name match
    SanitizeString(s, &mut s2);
    idnum = 0;
    while idnum < g.level.maxclients {
        let cl = &g.clients[idnum as usize];
        if cl.pers.connected == CON_CONNECTED {
            SanitizeString(&cstr(&cl.pers.netname), &mut n2);
            if cstr(&n2) == cstr(&s2) {
                return idnum;
            }
        }
        idnum += 1;
    }

    trap_SendServerCommand(to as c_int, &va!(c"print \"User %s is not on the server\n\"", s));
    -1
}

/*
==================
Cmd_Give_f

Give items to a client
==================
*/
pub fn Cmd_Give_f(ent: EntNum, g: &mut Game) {
    let give_all: qboolean;
    let mut i: c_int;

    if CheatsOk(ent, g) == 0 {
        return;
    }

    let client = g.ents[ent].client.n();
    let name = ConcatArgs(1);
    let name: &CStr = &name;

    if Q_stricmp(name, c"all") == 0 {
        give_all = qtrue;
    } else {
        give_all = qfalse;
    }

    if give_all != 0 || Q_stricmp(name, c"health") == 0 {
        g.ents[ent].health = g.clients[client].ps.stats[STAT_MAX_HEALTH as usize];
        if give_all == 0 {
            return;
        }
    }

    if give_all != 0 || Q_stricmp(name, c"weapons") == 0 {
        g.clients[client].ps.stats[STAT_WEAPONS as usize] =
            (1 << WP_NUM_WEAPONS) - 1 - (1 << WP_GRAPPLING_HOOK) - (1 << WP_NONE);
        if give_all == 0 {
            return;
        }
    }

    if give_all != 0 || Q_stricmp(name, c"ammo") == 0 {
        i = 0;
        while i < MAX_WEAPONS {
            g.clients[client].ps.ammo[i as usize] = 999;
            i += 1;
        }
        if give_all == 0 {
            return;
        }
    }

    if give_all != 0 || Q_stricmp(name, c"armor") == 0 {
        g.clients[client].ps.stats[STAT_ARMOR as usize] = 200;

        if give_all == 0 {
            return;
        }
    }

    let pers = &mut g.clients[client].ps.persistant;
    if Q_stricmp(name, c"excellent") == 0 {
        pers[PERS_EXCELLENT_COUNT as usize] = pers[PERS_EXCELLENT_COUNT as usize].wrapping_add(1);
        return;
    }
    if Q_stricmp(name, c"impressive") == 0 {
        pers[PERS_IMPRESSIVE_COUNT as usize] = pers[PERS_IMPRESSIVE_COUNT as usize].wrapping_add(1);
        return;
    }
    if Q_stricmp(name, c"gauntletaward") == 0 {
        pers[PERS_GAUNTLET_FRAG_COUNT as usize] = pers[PERS_GAUNTLET_FRAG_COUNT as usize].wrapping_add(1);
        return;
    }
    if Q_stricmp(name, c"defend") == 0 {
        pers[PERS_DEFEND_COUNT as usize] = pers[PERS_DEFEND_COUNT as usize].wrapping_add(1);
        return;
    }
    if Q_stricmp(name, c"assist") == 0 {
        pers[PERS_ASSIST_COUNT as usize] = pers[PERS_ASSIST_COUNT as usize].wrapping_add(1);
        return;
    }

    // spawn a specific item right on the player
    if give_all == 0 {
        let Some(it) = BG_FindItem(name) else {
            return;
        };

        let it_ent = G_Spawn(g);
        let origin = g.ents[ent].r.currentOrigin;
        VectorCopy(&origin, &mut g.ents[it_ent].s.origin);
        g.ents[it_ent].classname = bg_itemlist[it].classname;
        G_SpawnItem(it_ent, it, g);
        FinishSpawningItem(it_ent, g);
        let trace: trace_t = q3zero::zeroed();
        Touch_Item(it_ent, ent, Some(&trace), g);
        if g.ents[it_ent].inuse != 0 {
            G_FreeEntity(it_ent, g);
        }
    }
}

/*
==================
Cmd_God_f

Sets client to godmode

argv(0) god
==================
*/
pub fn Cmd_God_f(ent: EntNum, g: &mut Game) {
    let msg: &CStr;

    if CheatsOk(ent, g) == 0 {
        return;
    }

    g.ents[ent].flags ^= FL_GODMODE;
    if (g.ents[ent].flags & FL_GODMODE) == 0 {
        msg = c"godmode OFF\n";
    } else {
        msg = c"godmode ON\n";
    }

    trap_SendServerCommand(ent as c_int, &va!(c"print \"%s\"", msg));
}

/*
==================
Cmd_Notarget_f

Sets client to notarget

argv(0) notarget
==================
*/
pub fn Cmd_Notarget_f(ent: EntNum, g: &mut Game) {
    let msg: &CStr;

    if CheatsOk(ent, g) == 0 {
        return;
    }

    g.ents[ent].flags ^= FL_NOTARGET;
    if (g.ents[ent].flags & FL_NOTARGET) == 0 {
        msg = c"notarget OFF\n";
    } else {
        msg = c"notarget ON\n";
    }

    trap_SendServerCommand(ent as c_int, &va!(c"print \"%s\"", msg));
}

/*
==================
Cmd_Noclip_f

argv(0) noclip
==================
*/
pub fn Cmd_Noclip_f(ent: EntNum, g: &mut Game) {
    let msg: &CStr;

    if CheatsOk(ent, g) == 0 {
        return;
    }

    let client = g.ents[ent].client.n();
    if g.clients[client].noclip != 0 {
        msg = c"noclip OFF\n";
    } else {
        msg = c"noclip ON\n";
    }
    g.clients[client].noclip = (g.clients[client].noclip == 0) as qboolean;

    trap_SendServerCommand(ent as c_int, &va!(c"print \"%s\"", msg));
}

/*
==================
Cmd_LevelShot_f

This is just to help generate the level pictures
for the menus.  It goes to the intermission immediately
and sends over a command to the client to resize the view,
hide the scoreboard, and take a special screenshot
==================
*/
pub fn Cmd_LevelShot_f(ent: EntNum, g: &mut Game) {
    if CheatsOk(ent, g) == 0 {
        return;
    }

    // doesn't work in single player
    if g.cv.g_gametype.integer != 0 {
        trap_SendServerCommand(ent as c_int, c"print \"Must be in g_gametype 0 for levelshot\n\"");
        return;
    }

    BeginIntermission(g);
    trap_SendServerCommand(ent as c_int, c"clientLevelShot");
}

/*
==================
Cmd_LevelShot_f

This is just to help generate the level pictures
for the menus.  It goes to the intermission immediately
and sends over a command to the client to resize the view,
hide the scoreboard, and take a special screenshot
==================
*/
pub fn Cmd_TeamTask_f(ent: EntNum, g: &mut Game) {
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut arg: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];
    let task: c_int;
    let client: c_int = g.ents[ent].client.n() as c_int;

    if trap_Argc() != 2 {
        return;
    }
    trap_Argv(1, &mut arg);
    task = atoi(&cstr(&arg));

    trap_GetUserinfo(client, &mut userinfo);
    Info_SetValueForKey(&mut userinfo, c"teamtask", &va!(c"%d", task));
    trap_SetUserinfo(client, &cstr(&userinfo));
    ClientUserinfoChanged(client, g);
}

/*
=================
Cmd_Kill_f
=================
*/
pub fn Cmd_Kill_f(ent: EntNum, g: &mut Game) {
    let client = g.ents[ent].client.n();
    if g.clients[client].sess.sessionTeam == TEAM_SPECTATOR {
        return;
    }
    if g.ents[ent].health <= 0 {
        return;
    }
    g.ents[ent].flags &= !FL_GODMODE;
    g.ents[ent].health = -999;
    g.clients[client].ps.stats[STAT_HEALTH as usize] = g.ents[ent].health;
    player_die(ent, ent, ent, 100000, MOD_SUICIDE, g);
}

/*
=================
BroadCastTeamChange

Let everyone know about a team change
=================
*/
pub fn BroadcastTeamChange(client: usize, oldTeam: c_int, g: &Game) {
    let cl = &g.clients[client];
    if cl.sess.sessionTeam == TEAM_RED {
        trap_SendServerCommand(-1, &va!(c"cp \"%s^7 joined the red team.\n\"", cl.pers.netname));
    } else if cl.sess.sessionTeam == TEAM_BLUE {
        trap_SendServerCommand(-1, &va!(c"cp \"%s^7 joined the blue team.\n\"", cl.pers.netname));
    } else if cl.sess.sessionTeam == TEAM_SPECTATOR && oldTeam != TEAM_SPECTATOR {
        trap_SendServerCommand(-1, &va!(c"cp \"%s^7 joined the spectators.\n\"", cl.pers.netname));
    } else if cl.sess.sessionTeam == TEAM_FREE {
        trap_SendServerCommand(-1, &va!(c"cp \"%s^7 joined the battle.\n\"", cl.pers.netname));
    }
}

/*
=================
SetTeam
=================
*/
pub fn SetTeam(ent: EntNum, s: &CStr, g: &mut Game) {
    let mut team: c_int;
    let oldTeam: c_int;
    let clientNum: c_int;
    let mut specState: spectatorState_t;
    let mut specClient: c_int;
    let teamLeader: c_int;

    //
    // see what change is requested
    //
    let client = g.ents[ent].client.n();

    clientNum = client as c_int;
    specClient = 0;
    specState = SPECTATOR_NOT;
    if Q_stricmp(s, c"scoreboard") == 0 || Q_stricmp(s, c"score") == 0 {
        team = TEAM_SPECTATOR;
        specState = SPECTATOR_SCOREBOARD;
    } else if Q_stricmp(s, c"follow1") == 0 {
        team = TEAM_SPECTATOR;
        specState = SPECTATOR_FOLLOW;
        specClient = -1;
    } else if Q_stricmp(s, c"follow2") == 0 {
        team = TEAM_SPECTATOR;
        specState = SPECTATOR_FOLLOW;
        specClient = -2;
    } else if Q_stricmp(s, c"spectator") == 0 || Q_stricmp(s, c"s") == 0 {
        team = TEAM_SPECTATOR;
        specState = SPECTATOR_FREE;
    } else if g.cv.g_gametype.integer >= GT_TEAM {
        // if running a team game, assign player to one of the teams
        specState = SPECTATOR_NOT;
        if Q_stricmp(s, c"red") == 0 || Q_stricmp(s, c"r") == 0 {
            team = TEAM_RED;
        } else if Q_stricmp(s, c"blue") == 0 || Q_stricmp(s, c"b") == 0 {
            team = TEAM_BLUE;
        } else {
            // pick the team with the least number of players
            team = PickTeam(clientNum, g);
        }

        if g.cv.g_teamForceBalance.integer != 0 {
            let mut counts: [c_int; TEAM_NUM_TEAMS as usize] = [0; TEAM_NUM_TEAMS as usize];

            let pcn = g.clients[client].ps.clientNum;
            counts[TEAM_BLUE as usize] = TeamCount(pcn, TEAM_BLUE, g);
            counts[TEAM_RED as usize] = TeamCount(pcn, TEAM_RED, g);

            // We allow a spread of two
            if team == TEAM_RED && counts[TEAM_RED as usize] - counts[TEAM_BLUE as usize] > 1 {
                trap_SendServerCommand(pcn, c"cp \"Red team has too many players.\n\"");
                return; // ignore the request
            }
            if team == TEAM_BLUE && counts[TEAM_BLUE as usize] - counts[TEAM_RED as usize] > 1 {
                trap_SendServerCommand(pcn, c"cp \"Blue team has too many players.\n\"");
                return; // ignore the request
            }

            // It's ok, the team we are switching to has less or same number of players
        }
    } else {
        // force them to spectators if there aren't any spots free
        team = TEAM_FREE;
    }

    // override decision if limiting the players
    if (g.cv.g_gametype.integer == GT_TOURNAMENT) && g.level.numNonSpectatorClients >= 2 {
        team = TEAM_SPECTATOR;
    } else if g.cv.g_maxGameClients.integer > 0 && g.level.numNonSpectatorClients >= g.cv.g_maxGameClients.integer {
        team = TEAM_SPECTATOR;
    }

    //
    // decide if we will allow the change
    //
    oldTeam = g.clients[client].sess.sessionTeam;
    if team == oldTeam && team != TEAM_SPECTATOR {
        return;
    }

    //
    // execute the team change
    //

    // if the player was dead leave the body
    if g.clients[client].ps.stats[STAT_HEALTH as usize] <= 0 {
        CopyToBodyQue(ent, g);
    }

    // he starts at 'base'
    g.clients[client].pers.teamState.state = TEAM_BEGIN;
    if oldTeam != TEAM_SPECTATOR {
        // Kill him (makes sure he loses flags, etc)
        g.ents[ent].flags &= !FL_GODMODE;
        g.ents[ent].health = 0;
        g.clients[client].ps.stats[STAT_HEALTH as usize] = g.ents[ent].health;
        player_die(ent, ent, ent, 100000, MOD_SUICIDE, g);
    }
    // they go to the end of the line for tournements
    if team == TEAM_SPECTATOR {
        g.clients[client].sess.spectatorTime = g.level.time;
    }

    g.clients[client].sess.sessionTeam = team;
    g.clients[client].sess.spectatorState = specState;
    g.clients[client].sess.spectatorClient = specClient;

    g.clients[client].sess.teamLeader = qfalse;
    if team == TEAM_RED || team == TEAM_BLUE {
        teamLeader = TeamLeader(team, g);
        // if there is no team leader or the team leader is a bot and this client is not a bot
        if teamLeader == -1
            || ((g.ents[clientNum as usize].r.svFlags & SVF_BOT) == 0
                && (g.ents[teamLeader as usize].r.svFlags & SVF_BOT) != 0)
        {
            SetLeader(team, clientNum, g);
        }
    }
    // make sure there is a team leader on the team the player came from
    if oldTeam == TEAM_RED || oldTeam == TEAM_BLUE {
        CheckTeamLeader(oldTeam, g);
    }

    BroadcastTeamChange(client, oldTeam, g);

    // get and distribute relevent paramters
    ClientUserinfoChanged(clientNum, g);

    ClientBegin(clientNum, g);
}

/*
=================
StopFollowing

If the client being followed leaves the game, or you just want to drop
to free floating spectator mode
=================
*/
pub fn StopFollowing(ent: EntNum, g: &mut Game) {
    let client = g.ents[ent].client.n();
    g.clients[client].ps.persistant[PERS_TEAM as usize] = TEAM_SPECTATOR;
    g.clients[client].sess.sessionTeam = TEAM_SPECTATOR;
    g.clients[client].sess.spectatorState = SPECTATOR_FREE;
    g.clients[client].ps.pm_flags &= !PMF_FOLLOW;
    g.ents[ent].r.svFlags &= !SVF_BOT;
    g.clients[client].ps.clientNum = ent as c_int;
}

/*
=================
Cmd_Team_f
=================
*/
pub fn Cmd_Team_f(ent: EntNum, g: &mut Game) {
    let oldTeam: c_int;
    let mut s: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    let client = g.ents[ent].client.n();
    if trap_Argc() != 2 {
        oldTeam = g.clients[client].sess.sessionTeam;
        match oldTeam {
            TEAM_BLUE => trap_SendServerCommand(ent as c_int, c"print \"Blue team\n\""),
            TEAM_RED => trap_SendServerCommand(ent as c_int, c"print \"Red team\n\""),
            TEAM_FREE => trap_SendServerCommand(ent as c_int, c"print \"Free team\n\""),
            TEAM_SPECTATOR => trap_SendServerCommand(ent as c_int, c"print \"Spectator team\n\""),
            _ => {}
        }
        return;
    }

    if g.clients[client].switchTeamTime > g.level.time {
        trap_SendServerCommand(ent as c_int, c"print \"May not switch teams more than once per 5 seconds.\n\"");
        return;
    }

    // if they are playing a tournement game, count as a loss
    if (g.cv.g_gametype.integer == GT_TOURNAMENT) && g.clients[client].sess.sessionTeam == TEAM_FREE {
        g.clients[client].sess.losses = g.clients[client].sess.losses.wrapping_add(1);
    }

    trap_Argv(1, &mut s);

    SetTeam(ent, &cstr(&s), g);

    g.clients[client].switchTeamTime = g.level.time.wrapping_add(5000);
}

/*
=================
Cmd_Follow_f
=================
*/
pub fn Cmd_Follow_f(ent: EntNum, g: &mut Game) {
    let i: c_int;
    let mut arg: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    let client = g.ents[ent].client.n();
    if trap_Argc() != 2 {
        if g.clients[client].sess.spectatorState == SPECTATOR_FOLLOW {
            StopFollowing(ent, g);
        }
        return;
    }

    trap_Argv(1, &mut arg);
    i = ClientNumberFromString(ent, &cstr(&arg), g);
    if i == -1 {
        return;
    }

    // can't follow self
    if i as usize == client {
        return;
    }

    // can't follow another spectator
    if g.clients[i as usize].sess.sessionTeam == TEAM_SPECTATOR {
        return;
    }

    // if they are playing a tournement game, count as a loss
    if (g.cv.g_gametype.integer == GT_TOURNAMENT) && g.clients[client].sess.sessionTeam == TEAM_FREE {
        g.clients[client].sess.losses = g.clients[client].sess.losses.wrapping_add(1);
    }

    // first set them to spectator
    if g.clients[client].sess.sessionTeam != TEAM_SPECTATOR {
        SetTeam(ent, c"spectator", g);
    }

    g.clients[client].sess.spectatorState = SPECTATOR_FOLLOW;
    g.clients[client].sess.spectatorClient = i;
}

/*
=================
Cmd_FollowCycle_f
=================
*/
pub fn Cmd_FollowCycle_f(ent: EntNum, dir: c_int, g: &mut Game) {
    let mut clientnum: c_int;
    let original: c_int;

    let client = g.ents[ent].client.n();
    // if they are playing a tournement game, count as a loss
    if (g.cv.g_gametype.integer == GT_TOURNAMENT) && g.clients[client].sess.sessionTeam == TEAM_FREE {
        g.clients[client].sess.losses = g.clients[client].sess.losses.wrapping_add(1);
    }
    // first set them to spectator
    if g.clients[client].sess.spectatorState == SPECTATOR_NOT {
        SetTeam(ent, c"spectator", g);
    }

    if dir != 1 && dir != -1 {
        g_error!(c"Cmd_FollowCycle_f: bad dir %i", dir);
    }

    clientnum = g.clients[client].sess.spectatorClient;
    original = clientnum;
    loop {
        clientnum = clientnum.wrapping_add(dir);
        if clientnum >= g.level.maxclients {
            clientnum = 0;
        }
        if clientnum < 0 {
            clientnum = g.level.maxclients - 1;
        }

        // can only follow connected clients
        // can't follow another spectator
        if g.clients[clientnum as usize].pers.connected == CON_CONNECTED
            && g.clients[clientnum as usize].sess.sessionTeam != TEAM_SPECTATOR
        {
            // this is good, we can use it
            g.clients[client].sess.spectatorClient = clientnum;
            g.clients[client].sess.spectatorState = SPECTATOR_FOLLOW;
            return;
        }
        if clientnum == original {
            break;
        }
    }

    // leave it where it was
}

/*
==================
G_Say
==================
*/

fn G_SayTo(ent: EntNum, other: EntNum, mode: c_int, color: c_int, name: &CStr, message: &CStr, g: &mut Game) {
    if g.ents[other].inuse == 0 {
        return;
    }
    let Some(oc) = g.ents[other].client.get() else {
        return;
    };
    if g.clients[oc].pers.connected != CON_CONNECTED {
        return;
    }
    if mode == SAY_TEAM && OnSameTeam(ent, other, g) == 0 {
        return;
    }
    // no chatting to players in tournements
    if (g.cv.g_gametype.integer == GT_TOURNAMENT)
        && g.clients[oc].sess.sessionTeam == TEAM_FREE
        && g.clients[g.ents[ent].client.n()].sess.sessionTeam != TEAM_FREE
    {
        return;
    }

    trap_SendServerCommand(
        other as c_int,
        &va!(
            c"%s \"%s%c%c%s\"",
            if mode == SAY_TEAM { c"tchat" } else { c"chat" },
            name,
            q3shared::q_shared::Q_COLOR_ESCAPE as c_int,
            color,
            message,
        ),
    );
}

// #define EC		"\x19"

pub fn G_Say(ent: EntNum, target: Option<EntNum>, mut mode: c_int, chatText: &CStr, g: &mut Game) {
    let color: c_int;
    let mut name: [c_char; 64] = [0; 64];
    // don't let text be too long for malicious reasons
    let mut text: [c_char; MAX_SAY_TEXT as usize] = [0; MAX_SAY_TEXT as usize];
    let mut location: [c_char; 64] = [0; 64];
    let client = g.ents[ent].client.n();
    let netname = g.clients[client].pers.netname;

    if g.cv.g_gametype.integer < GT_TEAM && mode == SAY_TEAM {
        mode = SAY_ALL;
    }

    match mode {
        SAY_TEAM => {
            g_logprintf!(g, c"sayteam: %s: %s\n", netname, chatText);
            if Team_GetLocationMsg(ent, &mut location, g) != 0 {
                com_sprintf!(
                    &mut name,
                    c"\x19(%s%c%c\x19) (%s)\x19: ",
                    netname,
                    q3shared::q_shared::Q_COLOR_ESCAPE as c_int,
                    COLOR_WHITE as c_int,
                    location,
                );
            } else {
                com_sprintf!(&mut name, c"\x19(%s%c%c\x19)\x19: ", netname, q3shared::q_shared::Q_COLOR_ESCAPE as c_int, COLOR_WHITE as c_int);
            }
            color = COLOR_CYAN as c_int;
        }
        SAY_TELL => {
            // (the C reads target->client without a check; see the module comment)
            let same_team = match target {
                Some(t) => match g.ents[t].client.get() {
                    Some(tc) => {
                        g.cv.g_gametype.integer >= GT_TEAM
                            && g.clients[tc].sess.sessionTeam == g.clients[client].sess.sessionTeam
                    }
                    None => false,
                },
                None => false,
            };
            if same_team && Team_GetLocationMsg(ent, &mut location, g) != 0 {
                com_sprintf!(
                    &mut name,
                    c"\x19[%s%c%c\x19] (%s)\x19: ",
                    netname,
                    q3shared::q_shared::Q_COLOR_ESCAPE as c_int,
                    COLOR_WHITE as c_int,
                    location,
                );
            } else {
                com_sprintf!(&mut name, c"\x19[%s%c%c\x19]\x19: ", netname, q3shared::q_shared::Q_COLOR_ESCAPE as c_int, COLOR_WHITE as c_int);
            }
            color = COLOR_MAGENTA as c_int;
        }
        _ => {
            // default: SAY_ALL
            g_logprintf!(g, c"say: %s: %s\n", netname, chatText);
            com_sprintf!(&mut name, c"%s%c%c\x19: ", netname, q3shared::q_shared::Q_COLOR_ESCAPE as c_int, COLOR_WHITE as c_int);
            color = COLOR_GREEN as c_int;
        }
    }

    Q_strncpyz(&mut text, chatText);

    if let Some(target) = target {
        G_SayTo(ent, target, mode, color, &cstr(&name), &cstr(&text), g);
        return;
    }

    // echo the text to the console
    if g.cv.g_dedicated.integer != 0 {
        g_printf!(c"%s%s\n", name, text);
    }

    // send it to all the apropriate clients
    let mut j: c_int = 0;
    while j < g.level.maxclients {
        G_SayTo(ent, j as usize, mode, color, &cstr(&name), &cstr(&text), g);
        j += 1;
    }
}

/*
==================
Cmd_Say_f
==================
*/
fn Cmd_Say_f(ent: EntNum, mode: c_int, arg0: qboolean, g: &mut Game) {
    if trap_Argc() < 2 && arg0 == 0 {
        return;
    }

    let p = if arg0 != 0 { ConcatArgs(0) } else { ConcatArgs(1) };

    G_Say(ent, None, mode, &p, g);
}

/*
==================
Cmd_Tell_f
==================
*/
fn Cmd_Tell_f(ent: EntNum, g: &mut Game) {
    let targetNum: c_int;
    let mut arg: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    if trap_Argc() < 2 {
        return;
    }

    trap_Argv(1, &mut arg);
    targetNum = atoi(&cstr(&arg));
    if targetNum < 0 || targetNum >= g.level.maxclients {
        return;
    }

    let target = targetNum as usize;
    let Some(tc) = g.ents[target].client.get() else {
        return;
    };
    if g.ents[target].inuse == 0 {
        return;
    }

    let p = ConcatArgs(2);

    let mine = g.ents[ent].client.n();
    g_logprintf!(g, c"tell: %s to %s: %s\n", g.clients[mine].pers.netname, g.clients[tc].pers.netname, p);
    G_Say(ent, Some(target), SAY_TELL, &p, g);
    // don't tell to the player self if it was already directed to this player
    // also don't send the chat back to a bot
    if ent != target && (g.ents[ent].r.svFlags & SVF_BOT) == 0 {
        G_Say(ent, Some(ent), SAY_TELL, &p, g);
    }
}

fn G_VoiceTo(ent: EntNum, other: EntNum, mode: c_int, id: &CStr, voiceonly: qboolean, g: &mut Game) {
    let color: c_int;
    let cmd: &CStr;

    if g.ents[other].inuse == 0 {
        return;
    }
    if g.ents[other].client.is_none() {
        return;
    }
    if mode == SAY_TEAM && OnSameTeam(ent, other, g) == 0 {
        return;
    }
    // no chatting to players in tournements
    if g.cv.g_gametype.integer == GT_TOURNAMENT {
        return;
    }

    if mode == SAY_TEAM {
        color = COLOR_CYAN as c_int;
        cmd = c"vtchat";
    } else if mode == SAY_TELL {
        color = COLOR_MAGENTA as c_int;
        cmd = c"vtell";
    } else {
        color = COLOR_GREEN as c_int;
        cmd = c"vchat";
    }

    trap_SendServerCommand(
        other as c_int,
        &va!(c"%s %d %d %d %s", cmd, voiceonly, g.ents[ent].s.number, color, id),
    );
}

pub fn G_Voice(ent: EntNum, target: Option<EntNum>, mut mode: c_int, id: &CStr, voiceonly: qboolean, g: &mut Game) {
    let mut j: c_int;

    if g.cv.g_gametype.integer < GT_TEAM && mode == SAY_TEAM {
        mode = SAY_ALL;
    }

    if let Some(target) = target {
        G_VoiceTo(ent, target, mode, id, voiceonly, g);
        return;
    }

    // echo the text to the console
    if g.cv.g_dedicated.integer != 0 {
        g_printf!(c"voice: %s %s\n", g.clients[g.ents[ent].client.n()].pers.netname, id);
    }

    // send it to all the apropriate clients
    j = 0;
    while j < g.level.maxclients {
        G_VoiceTo(ent, j as usize, mode, id, voiceonly, g);
        j += 1;
    }
}

/*
==================
Cmd_Voice_f
==================
*/
fn Cmd_Voice_f(ent: EntNum, mode: c_int, arg0: qboolean, voiceonly: qboolean, g: &mut Game) {
    if trap_Argc() < 2 && arg0 == 0 {
        return;
    }

    let p = if arg0 != 0 { ConcatArgs(0) } else { ConcatArgs(1) };

    G_Voice(ent, None, mode, &p, voiceonly, g);
}

/*
==================
Cmd_VoiceTell_f
==================
*/
fn Cmd_VoiceTell_f(ent: EntNum, voiceonly: qboolean, g: &mut Game) {
    let targetNum: c_int;
    let mut arg: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    if trap_Argc() < 2 {
        return;
    }

    trap_Argv(1, &mut arg);
    targetNum = atoi(&cstr(&arg));
    if targetNum < 0 || targetNum >= g.level.maxclients {
        return;
    }

    let target = targetNum as usize;
    let Some(tc) = g.ents[target].client.get() else {
        return;
    };
    if g.ents[target].inuse == 0 {
        return;
    }

    let id = ConcatArgs(2);

    let mine = g.ents[ent].client.n();
    g_logprintf!(g, c"vtell: %s to %s: %s\n", g.clients[mine].pers.netname, g.clients[tc].pers.netname, id);
    G_Voice(ent, Some(target), SAY_TELL, &id, voiceonly, g);
    // don't tell to the player self if it was already directed to this player
    // also don't send the chat back to a bot
    if ent != target && (g.ents[ent].r.svFlags & SVF_BOT) == 0 {
        G_Voice(ent, Some(ent), SAY_TELL, &id, voiceonly, g);
    }
}

/*
==================
Cmd_VoiceTaunt_f
==================
*/
fn Cmd_VoiceTaunt_f(ent: EntNum, g: &mut Game) {
    let Some(client) = g.ents[ent].client.get() else {
        return;
    };

    // insult someone who just killed you
    if let Some(enemy) = g.ents[ent].enemy.get() {
        if let Some(ec) = g.ents[enemy].client.get() {
            if g.clients[ec].lastkilled_client == g.ents[ent].s.number {
                // i am a dead corpse
                if (g.ents[enemy].r.svFlags & SVF_BOT) == 0 {
                    G_Voice(ent, Some(enemy), SAY_TELL, VOICECHAT_DEATHINSULT, qfalse, g);
                }
                if (g.ents[ent].r.svFlags & SVF_BOT) == 0 {
                    G_Voice(ent, Some(ent), SAY_TELL, VOICECHAT_DEATHINSULT, qfalse, g);
                }
                g.ents[ent].enemy = EntIdx::NONE;
                return;
            }
        }
    }
    // insult someone you just killed
    if g.clients[client].lastkilled_client >= 0 && g.clients[client].lastkilled_client != g.ents[ent].s.number {
        let who = g.clients[client].lastkilled_client as usize;
        if let Some(wc) = g.ents[who].client.get() {
            // who is the person I just killed
            if g.clients[wc].lasthurt_mod == MOD_GAUNTLET {
                if (g.ents[who].r.svFlags & SVF_BOT) == 0 {
                    G_Voice(ent, Some(who), SAY_TELL, VOICECHAT_KILLGAUNTLET, qfalse, g);
                    // and I killed them with a gauntlet
                }
                if (g.ents[ent].r.svFlags & SVF_BOT) == 0 {
                    G_Voice(ent, Some(ent), SAY_TELL, VOICECHAT_KILLGAUNTLET, qfalse, g);
                }
            } else {
                if (g.ents[who].r.svFlags & SVF_BOT) == 0 {
                    G_Voice(ent, Some(who), SAY_TELL, VOICECHAT_KILLINSULT, qfalse, g);
                    // and I killed them with something else
                }
                if (g.ents[ent].r.svFlags & SVF_BOT) == 0 {
                    G_Voice(ent, Some(ent), SAY_TELL, VOICECHAT_KILLINSULT, qfalse, g);
                }
            }
            g.clients[client].lastkilled_client = -1;
            return;
        }
    }

    if g.cv.g_gametype.integer >= GT_TEAM {
        // praise a team mate who just got a reward
        for i in 0..MAX_CLIENTS {
            let who = i as usize;
            if let Some(wc) = g.ents[who].client.get() {
                if who != ent && g.clients[wc].sess.sessionTeam == g.clients[client].sess.sessionTeam {
                    if g.clients[wc].rewardTime > g.level.time {
                        if (g.ents[who].r.svFlags & SVF_BOT) == 0 {
                            G_Voice(ent, Some(who), SAY_TELL, VOICECHAT_PRAISE, qfalse, g);
                        }
                        if (g.ents[ent].r.svFlags & SVF_BOT) == 0 {
                            G_Voice(ent, Some(ent), SAY_TELL, VOICECHAT_PRAISE, qfalse, g);
                        }
                        return;
                    }
                }
            }
        }
    }

    // just say something
    G_Voice(ent, None, SAY_ALL, VOICECHAT_TAUNT, qfalse, g);
}

const gc_orders: [&CStr; 7] = [
    c"hold your position",
    c"hold this position",
    c"come here",
    c"cover me",
    c"guard location",
    c"search and destroy",
    c"report",
];

pub fn Cmd_GameCommand_f(ent: EntNum, g: &mut Game) {
    let player: c_int;
    let order: c_int;
    let mut str: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    trap_Argv(1, &mut str);
    player = atoi(&cstr(&str));
    trap_Argv(2, &mut str);
    order = atoi(&cstr(&str));

    if player < 0 || player >= MAX_CLIENTS {
        return;
    }
    // the C tests `order > 7` and reads gc_orders[7] (see the module comment)
    if order < 0 || order as usize >= gc_orders.len() {
        return;
    }
    G_Say(ent, Some(player as usize), SAY_TELL, gc_orders[order as usize], g);
    G_Say(ent, Some(ent), SAY_TELL, gc_orders[order as usize], g);
}

/*
==================
Cmd_Where_f
==================
*/
pub fn Cmd_Where_f(ent: EntNum, g: &mut Game) {
    trap_SendServerCommand(ent as c_int, &va!(c"print \"%s\n\"", vtos(&g.ents[ent].s.origin)));
}

const gameNames: [&CStr; 8] = [
    c"Free For All",
    c"Tournament",
    c"Single Player",
    c"Team Deathmatch",
    c"Capture the Flag",
    c"One Flag CTF",
    c"Overload",
    c"Harvester",
];

/*
==================
Cmd_CallVote_f
==================
*/
pub fn Cmd_CallVote_f(ent: EntNum, g: &mut Game) {
    let mut i: c_int;
    let mut arg1: [c_char; MAX_STRING_TOKENS as usize] = [0; MAX_STRING_TOKENS as usize];
    let mut arg2: [c_char; MAX_STRING_TOKENS as usize] = [0; MAX_STRING_TOKENS as usize];

    let client = g.ents[ent].client.n();
    if g.cv.g_allowVote.integer == 0 {
        trap_SendServerCommand(ent as c_int, c"print \"Voting not allowed here.\n\"");
        return;
    }

    if g.level.voteTime != 0 {
        trap_SendServerCommand(ent as c_int, c"print \"A vote is already in progress.\n\"");
        return;
    }
    if g.clients[client].pers.voteCount >= MAX_VOTE_COUNT {
        trap_SendServerCommand(ent as c_int, c"print \"You have called the maximum number of votes.\n\"");
        return;
    }
    if g.clients[client].sess.sessionTeam == TEAM_SPECTATOR {
        trap_SendServerCommand(ent as c_int, c"print \"Not allowed to call a vote as spectator.\n\"");
        return;
    }

    // make sure it is a valid command to vote on
    trap_Argv(1, &mut arg1);
    trap_Argv(2, &mut arg2);
    let arg1 = cstr(&arg1);
    let arg2 = cstr(&arg2);

    if arg1.to_bytes().contains(&b';') || arg2.to_bytes().contains(&b';') {
        trap_SendServerCommand(ent as c_int, c"print \"Invalid vote string.\n\"");
        return;
    }

    if Q_stricmp(&arg1, c"map_restart") == 0 {
    } else if Q_stricmp(&arg1, c"nextmap") == 0 {
    } else if Q_stricmp(&arg1, c"map") == 0 {
    } else if Q_stricmp(&arg1, c"g_gametype") == 0 {
    } else if Q_stricmp(&arg1, c"kick") == 0 {
    } else if Q_stricmp(&arg1, c"clientkick") == 0 {
    } else if Q_stricmp(&arg1, c"g_doWarmup") == 0 {
    } else if Q_stricmp(&arg1, c"timelimit") == 0 {
    } else if Q_stricmp(&arg1, c"fraglimit") == 0 {
    } else {
        trap_SendServerCommand(ent as c_int, c"print \"Invalid vote string.\n\"");
        trap_SendServerCommand(ent as c_int, c"print \"Vote commands are: map_restart, nextmap, map <mapname>, g_gametype <n>, kick <player>, clientkick <clientnum>, g_doWarmup, timelimit <time>, fraglimit <frags>.\n\"");
        return;
    }

    // if there is still a vote to be executed
    if g.level.voteExecuteTime != 0 {
        g.level.voteExecuteTime = 0;
        trap_SendConsoleCommand(EXEC_APPEND as c_int, &va!(c"%s\n", g.level.voteString));
    }

    // special case for g_gametype, check for bad values
    if Q_stricmp(&arg1, c"g_gametype") == 0 {
        i = atoi(&arg2);
        if i == GT_SINGLE_PLAYER || i < GT_FFA || i >= GT_MAX_GAME_TYPE {
            trap_SendServerCommand(ent as c_int, c"print \"Invalid gametype.\n\"");
            return;
        }

        com_sprintf!(&mut g.level.voteString, c"%s %d", arg1, i);
        com_sprintf!(&mut g.level.voteDisplayString, c"%s %s", arg1, gameNames[i as usize]);
    } else if Q_stricmp(&arg1, c"map") == 0 {
        // special case for map changes, we want to reset the nextmap setting
        // this allows a player to change maps, but not upset the map rotation
        let mut s: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

        trap_Cvar_VariableStringBuffer(c"nextmap", &mut s);
        if s[0] != 0 {
            com_sprintf!(&mut g.level.voteString, c"%s %s; set nextmap \"%s\"", arg1, arg2, s);
        } else {
            com_sprintf!(&mut g.level.voteString, c"%s %s", arg1, arg2);
        }
        com_sprintf!(&mut g.level.voteDisplayString, c"%s", g.level.voteString);
    } else if Q_stricmp(&arg1, c"nextmap") == 0 {
        let mut s: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

        trap_Cvar_VariableStringBuffer(c"nextmap", &mut s);
        if s[0] == 0 {
            trap_SendServerCommand(ent as c_int, c"print \"nextmap not set.\n\"");
            return;
        }
        com_sprintf!(&mut g.level.voteString, c"vstr nextmap");
        com_sprintf!(&mut g.level.voteDisplayString, c"%s", g.level.voteString);
    } else {
        com_sprintf!(&mut g.level.voteString, c"%s \"%s\"", arg1, arg2);
        com_sprintf!(&mut g.level.voteDisplayString, c"%s", g.level.voteString);
    }

    trap_SendServerCommand(-1, &va!(c"print \"%s called a vote.\n\"", g.clients[client].pers.netname));

    // start the voting, the caller autoamtically votes yes
    g.level.voteTime = g.level.time;
    g.level.voteYes = 1;
    g.level.voteNo = 0;

    i = 0;
    while i < g.level.maxclients {
        g.clients[i as usize].ps.eFlags &= !EF_VOTED;
        i += 1;
    }
    g.clients[client].ps.eFlags |= EF_VOTED;

    trap_SetConfigstring(CS_VOTE_TIME, va!(c"%i", g.level.voteTime).as_c_str());
    trap_SetConfigstring(CS_VOTE_STRING, cstr(&g.level.voteDisplayString).as_c_str());
    trap_SetConfigstring(CS_VOTE_YES, va!(c"%i", g.level.voteYes).as_c_str());
    trap_SetConfigstring(CS_VOTE_NO, va!(c"%i", g.level.voteNo).as_c_str());
}

/*
==================
Cmd_Vote_f
==================
*/
pub fn Cmd_Vote_f(ent: EntNum, g: &mut Game) {
    let mut msg: [c_char; 64] = [0; 64];

    let client = g.ents[ent].client.n();
    if g.level.voteTime == 0 {
        trap_SendServerCommand(ent as c_int, c"print \"No vote in progress.\n\"");
        return;
    }
    if g.clients[client].ps.eFlags & EF_VOTED != 0 {
        trap_SendServerCommand(ent as c_int, c"print \"Vote already cast.\n\"");
        return;
    }
    if g.clients[client].sess.sessionTeam == TEAM_SPECTATOR {
        trap_SendServerCommand(ent as c_int, c"print \"Not allowed to vote as spectator.\n\"");
        return;
    }

    trap_SendServerCommand(ent as c_int, c"print \"Vote cast.\n\"");

    g.clients[client].ps.eFlags |= EF_VOTED;

    trap_Argv(1, &mut msg);

    if msg[0] == b'y' as c_char || msg[1] == b'Y' as c_char || msg[1] == b'1' as c_char {
        g.level.voteYes = g.level.voteYes.wrapping_add(1);
        trap_SetConfigstring(CS_VOTE_YES, va!(c"%i", g.level.voteYes).as_c_str());
    } else {
        g.level.voteNo = g.level.voteNo.wrapping_add(1);
        trap_SetConfigstring(CS_VOTE_NO, va!(c"%i", g.level.voteNo).as_c_str());
    }

    // a majority will be determined in CheckVote, which will also account
    // for players entering or leaving
}

/*
==================
Cmd_CallTeamVote_f
==================
*/
pub fn Cmd_CallTeamVote_f(ent: EntNum, g: &mut Game) {
    let mut i: c_int;
    let team: c_int;
    let cs_offset: c_int;
    let mut arg1: [c_char; MAX_STRING_TOKENS as usize] = [0; MAX_STRING_TOKENS as usize];
    let mut arg2: [c_char; MAX_STRING_TOKENS as usize] = [0; MAX_STRING_TOKENS as usize];
    let arg2_size = MAX_STRING_TOKENS as usize;

    let client = g.ents[ent].client.n();
    team = g.clients[client].sess.sessionTeam;
    if team == TEAM_RED {
        cs_offset = 0;
    } else if team == TEAM_BLUE {
        cs_offset = 1;
    } else {
        return;
    }
    let co = cs_offset as usize;

    if g.cv.g_allowVote.integer == 0 {
        trap_SendServerCommand(ent as c_int, c"print \"Voting not allowed here.\n\"");
        return;
    }

    if g.level.teamVoteTime[co] != 0 {
        trap_SendServerCommand(ent as c_int, c"print \"A team vote is already in progress.\n\"");
        return;
    }
    if g.clients[client].pers.teamVoteCount >= MAX_VOTE_COUNT {
        trap_SendServerCommand(ent as c_int, c"print \"You have called the maximum number of team votes.\n\"");
        return;
    }
    if g.clients[client].sess.sessionTeam == TEAM_SPECTATOR {
        trap_SendServerCommand(ent as c_int, c"print \"Not allowed to call a vote as spectator.\n\"");
        return;
    }

    // make sure it is a valid command to vote on
    trap_Argv(1, &mut arg1);
    arg2[0] = 0;
    i = 2;
    while i < trap_Argc() {
        if i > 2 {
            // the C appends even when arg2 is full (see the module comment)
            let l = cstr(&arg2).to_bytes().len();
            if l + 1 < arg2_size {
                arg2[l] = b' ' as c_char;
                arg2[l + 1] = 0;
            }
        }
        let l = cstr(&arg2).to_bytes().len();
        trap_Argv(i, &mut arg2[l..]);
        i += 1;
    }

    if cstr(&arg1).to_bytes().contains(&b';') || cstr(&arg2).to_bytes().contains(&b';') {
        trap_SendServerCommand(ent as c_int, c"print \"Invalid vote string.\n\"");
        return;
    }

    if Q_stricmp(&cstr(&arg1), c"leader") == 0 {
        let mut netname: [c_char; MAX_NETNAME as usize] = [0; MAX_NETNAME as usize];
        let mut leader: [c_char; MAX_NETNAME as usize] = [0; MAX_NETNAME as usize];

        if arg2[0] == 0 {
            i = g.clients[client].ps.clientNum;
        } else {
            // numeric values are just slot numbers
            i = 0;
            while i < 3 {
                if arg2[i as usize] == 0 || arg2[i as usize] < b'0' as c_char || arg2[i as usize] > b'9' as c_char {
                    break;
                }
                i += 1;
            }
            if i >= 3 || arg2[i as usize] == 0 {
                i = atoi(&cstr(&arg2));
                if i < 0 || i >= g.level.maxclients {
                    trap_SendServerCommand(ent as c_int, &va!(c"print \"Bad client slot: %i\n\"", i));
                    return;
                }

                if g.ents[i as usize].inuse == 0 {
                    trap_SendServerCommand(ent as c_int, &va!(c"print \"Client %i is not active\n\"", i));
                    return;
                }
            } else {
                Q_strncpyz(&mut leader, &cstr(&arg2));
                Q_CleanStr(&mut leader);
                i = 0;
                while i < g.level.maxclients {
                    let cl = &g.clients[i as usize];
                    if cl.pers.connected == CON_DISCONNECTED {
                        i += 1;
                        continue;
                    }
                    if cl.sess.sessionTeam != team {
                        i += 1;
                        continue;
                    }
                    Q_strncpyz(&mut netname, &cstr(&cl.pers.netname));
                    Q_CleanStr(&mut netname);
                    if Q_stricmp(&cstr(&netname), &cstr(&leader)) == 0 {
                        break;
                    }
                    i += 1;
                }
                if i >= g.level.maxclients {
                    trap_SendServerCommand(
                        ent as c_int,
                        &va!(c"print \"%s is not a valid player on your team.\n\"", arg2),
                    );
                    return;
                }
            }
        }
        let text = va!(c"%d", i);
        Q_strncpyz(&mut arg2, &text);
    } else {
        trap_SendServerCommand(ent as c_int, c"print \"Invalid vote string.\n\"");
        trap_SendServerCommand(ent as c_int, c"print \"Team vote commands are: leader <player>.\n\"");
        return;
    }

    com_sprintf!(&mut g.level.teamVoteString[co], c"%s %s", arg1, arg2);

    i = 0;
    while i < g.level.maxclients {
        let cl = &g.clients[i as usize];
        if cl.pers.connected != CON_DISCONNECTED && cl.sess.sessionTeam == team {
            trap_SendServerCommand(i, &va!(c"print \"%s called a team vote.\n\"", g.clients[client].pers.netname));
        }
        i += 1;
    }

    // start the voting, the caller autoamtically votes yes
    g.level.teamVoteTime[co] = g.level.time;
    g.level.teamVoteYes[co] = 1;
    g.level.teamVoteNo[co] = 0;

    i = 0;
    while i < g.level.maxclients {
        if g.clients[i as usize].sess.sessionTeam == team {
            g.clients[i as usize].ps.eFlags &= !EF_TEAMVOTED;
        }
        i += 1;
    }
    g.clients[client].ps.eFlags |= EF_TEAMVOTED;

    trap_SetConfigstring(CS_TEAMVOTE_TIME + cs_offset, va!(c"%i", g.level.teamVoteTime[co]).as_c_str());
    trap_SetConfigstring(CS_TEAMVOTE_STRING + cs_offset, cstr(&g.level.teamVoteString[co]).as_c_str());
    trap_SetConfigstring(CS_TEAMVOTE_YES + cs_offset, va!(c"%i", g.level.teamVoteYes[co]).as_c_str());
    trap_SetConfigstring(CS_TEAMVOTE_NO + cs_offset, va!(c"%i", g.level.teamVoteNo[co]).as_c_str());
}

/*
==================
Cmd_TeamVote_f
==================
*/
pub fn Cmd_TeamVote_f(ent: EntNum, g: &mut Game) {
    let team: c_int;
    let cs_offset: c_int;
    let mut msg: [c_char; 64] = [0; 64];

    let client = g.ents[ent].client.n();
    team = g.clients[client].sess.sessionTeam;
    if team == TEAM_RED {
        cs_offset = 0;
    } else if team == TEAM_BLUE {
        cs_offset = 1;
    } else {
        return;
    }
    let co = cs_offset as usize;

    if g.level.teamVoteTime[co] == 0 {
        trap_SendServerCommand(ent as c_int, c"print \"No team vote in progress.\n\"");
        return;
    }
    if g.clients[client].ps.eFlags & EF_TEAMVOTED != 0 {
        trap_SendServerCommand(ent as c_int, c"print \"Team vote already cast.\n\"");
        return;
    }
    if g.clients[client].sess.sessionTeam == TEAM_SPECTATOR {
        trap_SendServerCommand(ent as c_int, c"print \"Not allowed to vote as spectator.\n\"");
        return;
    }

    trap_SendServerCommand(ent as c_int, c"print \"Team vote cast.\n\"");

    g.clients[client].ps.eFlags |= EF_TEAMVOTED;

    trap_Argv(1, &mut msg);

    if msg[0] == b'y' as c_char || msg[1] == b'Y' as c_char || msg[1] == b'1' as c_char {
        g.level.teamVoteYes[co] = g.level.teamVoteYes[co].wrapping_add(1);
        trap_SetConfigstring(CS_TEAMVOTE_YES + cs_offset, va!(c"%i", g.level.teamVoteYes[co]).as_c_str());
    } else {
        g.level.teamVoteNo[co] = g.level.teamVoteNo[co].wrapping_add(1);
        trap_SetConfigstring(CS_TEAMVOTE_NO + cs_offset, va!(c"%i", g.level.teamVoteNo[co]).as_c_str());
    }

    // a majority will be determined in TeamCheckVote, which will also account
    // for players entering or leaving
}

/*
=================
Cmd_SetViewpos_f
=================
*/
pub fn Cmd_SetViewpos_f(ent: EntNum, g: &mut Game) {
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut buffer: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    if g.cv.g_cheats.integer == 0 {
        trap_SendServerCommand(ent as c_int, c"print \"Cheats are not enabled on this server.\n\"");
        return;
    }
    if trap_Argc() != 5 {
        trap_SendServerCommand(ent as c_int, c"print \"usage: setviewpos x y z yaw\n\"");
        return;
    }

    VectorClear(&mut angles);
    for i in 0..3 {
        trap_Argv(i + 1, &mut buffer);
        origin[i as usize] = atof(&cstr(&buffer));
    }

    trap_Argv(4, &mut buffer);
    angles[YAW] = atof(&cstr(&buffer));

    TeleportPlayer(ent, &origin, &angles, g);
}

/*
=================
Cmd_Stats_f
=================
*/
pub fn Cmd_Stats_f(_ent: EntNum) {
    /*
    int max, n, i;

    max = trap_AAS_PointReachabilityAreaIndex( NULL );

    n = 0;
    for ( i = 0; i < max; i++ ) {
        if ( ent->client->areabits[i >> 3] & (1 << (i & 7)) )
            n++;
    }

    //trap_SendServerCommand( ent-g_entities, va("print \"visited %d of %d areas\n\"", n, max));
    trap_SendServerCommand( ent-g_entities, va("print \"%d%% level coverage\n\"", n * 100 / max));
    */
}

/*
=================
ClientCommand
=================
*/
pub fn ClientCommand(clientNum: c_int, g: &mut Game) {
    let mut cmd_: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    let ent = clientNum as usize;
    if g.ents[ent].client.is_none() {
        return; // not fully in game yet
    }

    trap_Argv(0, &mut cmd_);
    let cmd = cstr(&cmd_);

    if Q_stricmp(&cmd, c"say") == 0 {
        Cmd_Say_f(ent, SAY_ALL, qfalse, g);
        return;
    }
    if Q_stricmp(&cmd, c"say_team") == 0 {
        Cmd_Say_f(ent, SAY_TEAM, qfalse, g);
        return;
    }
    if Q_stricmp(&cmd, c"tell") == 0 {
        Cmd_Tell_f(ent, g);
        return;
    }
    if Q_stricmp(&cmd, c"vsay") == 0 {
        Cmd_Voice_f(ent, SAY_ALL, qfalse, qfalse, g);
        return;
    }
    if Q_stricmp(&cmd, c"vsay_team") == 0 {
        Cmd_Voice_f(ent, SAY_TEAM, qfalse, qfalse, g);
        return;
    }
    if Q_stricmp(&cmd, c"vtell") == 0 {
        Cmd_VoiceTell_f(ent, qfalse, g);
        return;
    }
    if Q_stricmp(&cmd, c"vosay") == 0 {
        Cmd_Voice_f(ent, SAY_ALL, qfalse, qtrue, g);
        return;
    }
    if Q_stricmp(&cmd, c"vosay_team") == 0 {
        Cmd_Voice_f(ent, SAY_TEAM, qfalse, qtrue, g);
        return;
    }
    if Q_stricmp(&cmd, c"votell") == 0 {
        Cmd_VoiceTell_f(ent, qtrue, g);
        return;
    }
    if Q_stricmp(&cmd, c"vtaunt") == 0 {
        Cmd_VoiceTaunt_f(ent, g);
        return;
    }
    if Q_stricmp(&cmd, c"score") == 0 {
        Cmd_Score_f(ent, g);
        return;
    }

    // ignore all other commands when at intermission
    if g.level.intermissiontime != 0 {
        Cmd_Say_f(ent, qfalse as c_int, qtrue, g);
        return;
    }

    if Q_stricmp(&cmd, c"give") == 0 {
        Cmd_Give_f(ent, g);
    } else if Q_stricmp(&cmd, c"god") == 0 {
        Cmd_God_f(ent, g);
    } else if Q_stricmp(&cmd, c"notarget") == 0 {
        Cmd_Notarget_f(ent, g);
    } else if Q_stricmp(&cmd, c"noclip") == 0 {
        Cmd_Noclip_f(ent, g);
    } else if Q_stricmp(&cmd, c"kill") == 0 {
        Cmd_Kill_f(ent, g);
    } else if Q_stricmp(&cmd, c"teamtask") == 0 {
        Cmd_TeamTask_f(ent, g);
    } else if Q_stricmp(&cmd, c"levelshot") == 0 {
        Cmd_LevelShot_f(ent, g);
    } else if Q_stricmp(&cmd, c"follow") == 0 {
        Cmd_Follow_f(ent, g);
    } else if Q_stricmp(&cmd, c"follownext") == 0 {
        Cmd_FollowCycle_f(ent, 1, g);
    } else if Q_stricmp(&cmd, c"followprev") == 0 {
        Cmd_FollowCycle_f(ent, -1, g);
    } else if Q_stricmp(&cmd, c"team") == 0 {
        Cmd_Team_f(ent, g);
    } else if Q_stricmp(&cmd, c"where") == 0 {
        Cmd_Where_f(ent, g);
    } else if Q_stricmp(&cmd, c"callvote") == 0 {
        Cmd_CallVote_f(ent, g);
    } else if Q_stricmp(&cmd, c"vote") == 0 {
        Cmd_Vote_f(ent, g);
    } else if Q_stricmp(&cmd, c"callteamvote") == 0 {
        Cmd_CallTeamVote_f(ent, g);
    } else if Q_stricmp(&cmd, c"teamvote") == 0 {
        Cmd_TeamVote_f(ent, g);
    } else if Q_stricmp(&cmd, c"gc") == 0 {
        Cmd_GameCommand_f(ent, g);
    } else if Q_stricmp(&cmd, c"setviewpos") == 0 {
        Cmd_SetViewpos_f(ent, g);
    } else if Q_stricmp(&cmd, c"stats") == 0 {
        Cmd_Stats_f(ent);
    } else {
        trap_SendServerCommand(clientNum, &va!(c"print \"unknown cmd %s\n\"", cmd));
    }
}
