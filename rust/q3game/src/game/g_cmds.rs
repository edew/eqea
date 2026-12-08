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

#[inline(always)]
unsafe fn g_ent(n: c_int) -> *mut gentity_t {
    (addr_of_mut!(g_entities) as *mut gentity_t).offset(n as isize)
}

#[inline(always)]
unsafe fn ent_num(e: *const gentity_t) -> c_int {
    e.offset_from(addr_of!(g_entities) as *const gentity_t) as c_int
}

// #include "../../ui/menudef.h"			// for the voice chats
const VOICECHAT_KILLINSULT: *const c_char = c!("kill_insult"); // I just killed you
const VOICECHAT_TAUNT: *const c_char = c!("taunt"); // I want to taunt you
const VOICECHAT_DEATHINSULT: *const c_char = c!("death_insult"); // you just killed me
const VOICECHAT_KILLGAUNTLET: *const c_char = c!("kill_gauntlet"); // I just killed you with the gauntlet
const VOICECHAT_PRAISE: *const c_char = c!("praise"); // you did something good

/*
==================
DeathmatchScoreboardMessage

==================
*/
#[no_mangle]
pub unsafe extern "C" fn DeathmatchScoreboardMessage(ent: *mut gentity_t) {
    let mut entry: [c_char; 1024] = [0; 1024];
    let mut string: [c_char; 1400] = [0; 1400];
    let mut stringlength: c_int;
    let mut i: c_int;
    let mut j: c_int;
    let mut cl: *mut gclient_t;
    let numSorted: c_int;
    let scoreFlags: c_int;
    let mut accuracy: c_int;
    let mut perfect: c_int;

    // send the latest information on all clients
    string[0] = 0;
    stringlength = 0;
    scoreFlags = 0;

    numSorted = level.numConnectedClients;

    i = 0;
    while i < numSorted {
        let ping: c_int;

        cl = level.clients.offset(level.sortedClients[i as usize] as isize);

        if (*cl).pers.connected == CON_CONNECTING {
            ping = -1;
        } else {
            ping = if (*cl).ps.ping < 999 { (*cl).ps.ping } else { 999 };
        }

        if (*cl).accuracy_shots != 0 {
            accuracy = (*cl).accuracy_hits.wrapping_mul(100).wrapping_div((*cl).accuracy_shots);
        } else {
            accuracy = 0;
        }
        perfect = if (*cl).ps.persistant[PERS_RANK as usize] == 0 && (*cl).ps.persistant[PERS_KILLED as usize] == 0 {
            1
        } else {
            0
        };

        Com_sprintf(
            entry.as_mut_ptr(),
            size_of_val(&entry) as c_int,
            c!(" %i %i %i %i %i %i %i %i %i %i %i %i %i %i"),
            level.sortedClients[i as usize],
            (*cl).ps.persistant[PERS_SCORE as usize],
            ping,
            level.time.wrapping_sub((*cl).pers.enterTime) / 60000,
            scoreFlags,
            (*g_ent(level.sortedClients[i as usize])).s.powerups,
            accuracy,
            (*cl).ps.persistant[PERS_IMPRESSIVE_COUNT as usize],
            (*cl).ps.persistant[PERS_EXCELLENT_COUNT as usize],
            (*cl).ps.persistant[PERS_GAUNTLET_FRAG_COUNT as usize],
            (*cl).ps.persistant[PERS_DEFEND_COUNT as usize],
            (*cl).ps.persistant[PERS_ASSIST_COUNT as usize],
            perfect,
            (*cl).ps.persistant[PERS_CAPTURES as usize],
        );
        j = strlen(entry.as_ptr()) as c_int;
        if stringlength + j > 1024 {
            break;
        }
        strcpy(string.as_mut_ptr().offset(stringlength as isize), entry.as_ptr());
        stringlength += j;
        i += 1;
    }

    trap_SendServerCommand(
        ent_num(ent),
        va(
            c!("scores %i %i %i%s"),
            i,
            level.teamScores[TEAM_RED as usize],
            level.teamScores[TEAM_BLUE as usize],
            string.as_ptr(),
        ),
    );
}

/*
==================
Cmd_Score_f

Request current scoreboard information
==================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_Score_f(ent: *mut gentity_t) {
    DeathmatchScoreboardMessage(ent);
}

/*
==================
CheatsOk
==================
*/
#[no_mangle]
pub unsafe extern "C" fn CheatsOk(ent: *mut gentity_t) -> qboolean {
    if g_cheats.integer == 0 {
        trap_SendServerCommand(ent_num(ent), va(c!("print \"Cheats are not enabled on this server.\n\"")));
        return qfalse;
    }
    if (*ent).health <= 0 {
        trap_SendServerCommand(ent_num(ent), va(c!("print \"You must be alive to use this command.\n\"")));
        return qfalse;
    }
    qtrue
}

/*
==================
ConcatArgs
==================
*/
static mut line: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

#[no_mangle]
pub unsafe extern "C" fn ConcatArgs(start: c_int) -> *mut c_char {
    let mut i: c_int;
    let c: c_int;
    let mut tlen: c_int;
    let mut len: c_int;
    let mut arg: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];
    let line_p = addr_of_mut!(line) as *mut c_char;

    len = 0;
    c = trap_Argc();
    i = start;
    while i < c {
        trap_Argv(i, arg.as_mut_ptr(), size_of_val(&arg) as c_int);
        tlen = strlen(arg.as_ptr()) as c_int;
        if len + tlen >= MAX_STRING_CHARS - 1 {
            break;
        }
        memcpy(line_p.offset(len as isize) as *mut c_void, arg.as_ptr() as *const c_void, tlen as usize);
        len += tlen;
        if i != c - 1 {
            *line_p.offset(len as isize) = b' ' as c_char;
            len += 1;
        }
        i += 1;
    }

    *line_p.offset(len as isize) = 0;

    line_p
}

/*
==================
SanitizeString

Remove case and control characters
==================
*/
#[no_mangle]
pub unsafe extern "C" fn SanitizeString(mut in_: *mut c_char, mut out: *mut c_char) {
    while *in_ != 0 {
        if *in_ == 27 {
            if *in_.add(1) == 0 {
                // the C skips the terminator here (see the module comment)
                break;
            }
            in_ = in_.add(2); // skip color code
            continue;
        }
        if *in_ < 32 {
            in_ = in_.add(1);
            continue;
        }
        *out = tolower(*in_ as c_int) as c_char;
        out = out.add(1);
        in_ = in_.add(1);
    }

    *out = 0;
}

/*
==================
ClientNumberFromString

Returns a player number for either a number or name string
Returns -1 if invalid
==================
*/
#[no_mangle]
pub unsafe extern "C" fn ClientNumberFromString(to: *mut gentity_t, s: *mut c_char) -> c_int {
    let mut cl: *mut gclient_t;
    let mut idnum: c_int;
    let mut s2: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];
    let mut n2: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

    // numeric values are just slot numbers
    if *s >= b'0' as c_char && *s <= b'9' as c_char {
        idnum = atoi(s);
        if idnum < 0 || idnum >= level.maxclients {
            trap_SendServerCommand(ent_num(to), va(c!("print \"Bad client slot: %i\n\""), idnum));
            return -1;
        }

        cl = level.clients.offset(idnum as isize);
        if (*cl).pers.connected != CON_CONNECTED {
            trap_SendServerCommand(ent_num(to), va(c!("print \"Client %i is not active\n\""), idnum));
            return -1;
        }
        return idnum;
    }

    // check for a name match
    SanitizeString(s, s2.as_mut_ptr());
    idnum = 0;
    cl = level.clients;
    while idnum < level.maxclients {
        if (*cl).pers.connected == CON_CONNECTED {
            SanitizeString((*cl).pers.netname.as_mut_ptr(), n2.as_mut_ptr());
            if strcmp(n2.as_ptr(), s2.as_ptr()) == 0 {
                return idnum;
            }
        }
        idnum += 1;
        cl = cl.add(1);
    }

    trap_SendServerCommand(ent_num(to), va(c!("print \"User %s is not on the server\n\""), s));
    -1
}

/*
==================
Cmd_Give_f

Give items to a client
==================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_Give_f(ent: *mut gentity_t) {
    let name: *mut c_char;
    let it: *mut gitem_t;
    let mut i: c_int;
    let give_all: qboolean;
    let it_ent: *mut gentity_t;
    let mut trace: trace_t = core::mem::zeroed();

    if CheatsOk(ent) == 0 {
        return;
    }

    name = ConcatArgs(1);

    if Q_stricmp(name, c!("all")) == 0 {
        give_all = qtrue;
    } else {
        give_all = qfalse;
    }

    if give_all != 0 || Q_stricmp(name, c!("health")) == 0 {
        (*ent).health = (*(*ent).client).ps.stats[STAT_MAX_HEALTH as usize];
        if give_all == 0 {
            return;
        }
    }

    if give_all != 0 || Q_stricmp(name, c!("weapons")) == 0 {
        (*(*ent).client).ps.stats[STAT_WEAPONS as usize] =
            (1 << WP_NUM_WEAPONS) - 1 - (1 << WP_GRAPPLING_HOOK) - (1 << WP_NONE);
        if give_all == 0 {
            return;
        }
    }

    if give_all != 0 || Q_stricmp(name, c!("ammo")) == 0 {
        i = 0;
        while i < MAX_WEAPONS {
            (*(*ent).client).ps.ammo[i as usize] = 999;
            i += 1;
        }
        if give_all == 0 {
            return;
        }
    }

    if give_all != 0 || Q_stricmp(name, c!("armor")) == 0 {
        (*(*ent).client).ps.stats[STAT_ARMOR as usize] = 200;

        if give_all == 0 {
            return;
        }
    }

    let pers = &mut (*(*ent).client).ps.persistant;
    if Q_stricmp(name, c!("excellent")) == 0 {
        pers[PERS_EXCELLENT_COUNT as usize] = pers[PERS_EXCELLENT_COUNT as usize].wrapping_add(1);
        return;
    }
    if Q_stricmp(name, c!("impressive")) == 0 {
        pers[PERS_IMPRESSIVE_COUNT as usize] = pers[PERS_IMPRESSIVE_COUNT as usize].wrapping_add(1);
        return;
    }
    if Q_stricmp(name, c!("gauntletaward")) == 0 {
        pers[PERS_GAUNTLET_FRAG_COUNT as usize] = pers[PERS_GAUNTLET_FRAG_COUNT as usize].wrapping_add(1);
        return;
    }
    if Q_stricmp(name, c!("defend")) == 0 {
        pers[PERS_DEFEND_COUNT as usize] = pers[PERS_DEFEND_COUNT as usize].wrapping_add(1);
        return;
    }
    if Q_stricmp(name, c!("assist")) == 0 {
        pers[PERS_ASSIST_COUNT as usize] = pers[PERS_ASSIST_COUNT as usize].wrapping_add(1);
        return;
    }

    // spawn a specific item right on the player
    if give_all == 0 {
        it = BG_FindItem(name);
        if it.is_null() {
            return;
        }

        it_ent = G_Spawn();
        VectorCopy((*ent).r.currentOrigin.as_ptr(), (*it_ent).s.origin.as_mut_ptr());
        (*it_ent).classname = (*it).classname;
        G_SpawnItem(it_ent, it);
        FinishSpawningItem(it_ent);
        memset(addr_of_mut!(trace) as *mut c_void, 0, size_of::<trace_t>());
        Touch_Item(it_ent, ent, &mut trace);
        if (*it_ent).inuse != 0 {
            G_FreeEntity(it_ent);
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
#[no_mangle]
pub unsafe extern "C" fn Cmd_God_f(ent: *mut gentity_t) {
    let msg: *const c_char;

    if CheatsOk(ent) == 0 {
        return;
    }

    (*ent).flags ^= FL_GODMODE;
    if ((*ent).flags & FL_GODMODE) == 0 {
        msg = c!("godmode OFF\n");
    } else {
        msg = c!("godmode ON\n");
    }

    trap_SendServerCommand(ent_num(ent), va(c!("print \"%s\""), msg));
}

/*
==================
Cmd_Notarget_f

Sets client to notarget

argv(0) notarget
==================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_Notarget_f(ent: *mut gentity_t) {
    let msg: *const c_char;

    if CheatsOk(ent) == 0 {
        return;
    }

    (*ent).flags ^= FL_NOTARGET;
    if ((*ent).flags & FL_NOTARGET) == 0 {
        msg = c!("notarget OFF\n");
    } else {
        msg = c!("notarget ON\n");
    }

    trap_SendServerCommand(ent_num(ent), va(c!("print \"%s\""), msg));
}

/*
==================
Cmd_Noclip_f

argv(0) noclip
==================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_Noclip_f(ent: *mut gentity_t) {
    let msg: *const c_char;

    if CheatsOk(ent) == 0 {
        return;
    }

    if (*(*ent).client).noclip != 0 {
        msg = c!("noclip OFF\n");
    } else {
        msg = c!("noclip ON\n");
    }
    (*(*ent).client).noclip = ((*(*ent).client).noclip == 0) as qboolean;

    trap_SendServerCommand(ent_num(ent), va(c!("print \"%s\""), msg));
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
#[no_mangle]
pub unsafe extern "C" fn Cmd_LevelShot_f(ent: *mut gentity_t) {
    if CheatsOk(ent) == 0 {
        return;
    }

    // doesn't work in single player
    if g_gametype.integer != 0 {
        trap_SendServerCommand(ent_num(ent), c!("print \"Must be in g_gametype 0 for levelshot\n\""));
        return;
    }

    BeginIntermission();
    trap_SendServerCommand(ent_num(ent), c!("clientLevelShot"));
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
#[no_mangle]
pub unsafe extern "C" fn Cmd_TeamTask_f(ent: *mut gentity_t) {
    let mut userinfo: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];
    let mut arg: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];
    let task: c_int;
    let client: c_int = (*ent).client.offset_from(level.clients) as c_int;

    if trap_Argc() != 2 {
        return;
    }
    trap_Argv(1, arg.as_mut_ptr(), size_of_val(&arg) as c_int);
    task = atoi(arg.as_ptr());

    trap_GetUserinfo(client, userinfo.as_mut_ptr(), size_of_val(&userinfo) as c_int);
    Info_SetValueForKey(userinfo.as_mut_ptr(), c!("teamtask"), va(c!("%d"), task));
    trap_SetUserinfo(client, userinfo.as_ptr());
    ClientUserinfoChanged(client);
}

/*
=================
Cmd_Kill_f
=================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_Kill_f(ent: *mut gentity_t) {
    if (*(*ent).client).sess.sessionTeam == TEAM_SPECTATOR {
        return;
    }
    if (*ent).health <= 0 {
        return;
    }
    (*ent).flags &= !FL_GODMODE;
    (*ent).health = -999;
    (*(*ent).client).ps.stats[STAT_HEALTH as usize] = (*ent).health;
    player_die(ent, ent, ent, 100000, MOD_SUICIDE);
}

/*
=================
BroadCastTeamChange

Let everyone know about a team change
=================
*/
#[no_mangle]
pub unsafe extern "C" fn BroadcastTeamChange(client: *mut gclient_t, oldTeam: c_int) {
    if (*client).sess.sessionTeam == TEAM_RED {
        trap_SendServerCommand(-1, va(c!("cp \"%s^7 joined the red team.\n\""), (*client).pers.netname.as_ptr()));
    } else if (*client).sess.sessionTeam == TEAM_BLUE {
        trap_SendServerCommand(-1, va(c!("cp \"%s^7 joined the blue team.\n\""), (*client).pers.netname.as_ptr()));
    } else if (*client).sess.sessionTeam == TEAM_SPECTATOR && oldTeam != TEAM_SPECTATOR {
        trap_SendServerCommand(-1, va(c!("cp \"%s^7 joined the spectators.\n\""), (*client).pers.netname.as_ptr()));
    } else if (*client).sess.sessionTeam == TEAM_FREE {
        trap_SendServerCommand(-1, va(c!("cp \"%s^7 joined the battle.\n\""), (*client).pers.netname.as_ptr()));
    }
}

/*
=================
SetTeam
=================
*/
#[no_mangle]
pub unsafe extern "C" fn SetTeam(ent: *mut gentity_t, s: *mut c_char) {
    let mut team: c_int;
    let oldTeam: c_int;
    let client: *mut gclient_t;
    let clientNum: c_int;
    let mut specState: spectatorState_t;
    let mut specClient: c_int;
    let teamLeader: c_int;

    //
    // see what change is requested
    //
    client = (*ent).client;

    clientNum = client.offset_from(level.clients) as c_int;
    specClient = 0;
    specState = SPECTATOR_NOT;
    if Q_stricmp(s, c!("scoreboard")) == 0 || Q_stricmp(s, c!("score")) == 0 {
        team = TEAM_SPECTATOR;
        specState = SPECTATOR_SCOREBOARD;
    } else if Q_stricmp(s, c!("follow1")) == 0 {
        team = TEAM_SPECTATOR;
        specState = SPECTATOR_FOLLOW;
        specClient = -1;
    } else if Q_stricmp(s, c!("follow2")) == 0 {
        team = TEAM_SPECTATOR;
        specState = SPECTATOR_FOLLOW;
        specClient = -2;
    } else if Q_stricmp(s, c!("spectator")) == 0 || Q_stricmp(s, c!("s")) == 0 {
        team = TEAM_SPECTATOR;
        specState = SPECTATOR_FREE;
    } else if g_gametype.integer >= GT_TEAM {
        // if running a team game, assign player to one of the teams
        specState = SPECTATOR_NOT;
        if Q_stricmp(s, c!("red")) == 0 || Q_stricmp(s, c!("r")) == 0 {
            team = TEAM_RED;
        } else if Q_stricmp(s, c!("blue")) == 0 || Q_stricmp(s, c!("b")) == 0 {
            team = TEAM_BLUE;
        } else {
            // pick the team with the least number of players
            team = PickTeam(clientNum);
        }

        if g_teamForceBalance.integer != 0 {
            let mut counts: [c_int; TEAM_NUM_TEAMS as usize] = [0; TEAM_NUM_TEAMS as usize];

            counts[TEAM_BLUE as usize] = TeamCount((*(*ent).client).ps.clientNum, TEAM_BLUE);
            counts[TEAM_RED as usize] = TeamCount((*(*ent).client).ps.clientNum, TEAM_RED);

            // We allow a spread of two
            if team == TEAM_RED && counts[TEAM_RED as usize] - counts[TEAM_BLUE as usize] > 1 {
                trap_SendServerCommand((*(*ent).client).ps.clientNum, c!("cp \"Red team has too many players.\n\""));
                return; // ignore the request
            }
            if team == TEAM_BLUE && counts[TEAM_BLUE as usize] - counts[TEAM_RED as usize] > 1 {
                trap_SendServerCommand((*(*ent).client).ps.clientNum, c!("cp \"Blue team has too many players.\n\""));
                return; // ignore the request
            }

            // It's ok, the team we are switching to has less or same number of players
        }
    } else {
        // force them to spectators if there aren't any spots free
        team = TEAM_FREE;
    }

    // override decision if limiting the players
    if (g_gametype.integer == GT_TOURNAMENT) && level.numNonSpectatorClients >= 2 {
        team = TEAM_SPECTATOR;
    } else if g_maxGameClients.integer > 0 && level.numNonSpectatorClients >= g_maxGameClients.integer {
        team = TEAM_SPECTATOR;
    }

    //
    // decide if we will allow the change
    //
    oldTeam = (*client).sess.sessionTeam;
    if team == oldTeam && team != TEAM_SPECTATOR {
        return;
    }

    //
    // execute the team change
    //

    // if the player was dead leave the body
    if (*client).ps.stats[STAT_HEALTH as usize] <= 0 {
        CopyToBodyQue(ent);
    }

    // he starts at 'base'
    (*client).pers.teamState.state = TEAM_BEGIN;
    if oldTeam != TEAM_SPECTATOR {
        // Kill him (makes sure he loses flags, etc)
        (*ent).flags &= !FL_GODMODE;
        (*ent).health = 0;
        (*(*ent).client).ps.stats[STAT_HEALTH as usize] = (*ent).health;
        player_die(ent, ent, ent, 100000, MOD_SUICIDE);
    }
    // they go to the end of the line for tournements
    if team == TEAM_SPECTATOR {
        (*client).sess.spectatorTime = level.time;
    }

    (*client).sess.sessionTeam = team;
    (*client).sess.spectatorState = specState;
    (*client).sess.spectatorClient = specClient;

    (*client).sess.teamLeader = qfalse;
    if team == TEAM_RED || team == TEAM_BLUE {
        teamLeader = TeamLeader(team);
        // if there is no team leader or the team leader is a bot and this client is not a bot
        if teamLeader == -1
            || (((*g_ent(clientNum)).r.svFlags & SVF_BOT) == 0 && ((*g_ent(teamLeader)).r.svFlags & SVF_BOT) != 0)
        {
            SetLeader(team, clientNum);
        }
    }
    // make sure there is a team leader on the team the player came from
    if oldTeam == TEAM_RED || oldTeam == TEAM_BLUE {
        CheckTeamLeader(oldTeam);
    }

    BroadcastTeamChange(client, oldTeam);

    // get and distribute relevent paramters
    ClientUserinfoChanged(clientNum);

    ClientBegin(clientNum);
}

/*
=================
StopFollowing

If the client being followed leaves the game, or you just want to drop
to free floating spectator mode
=================
*/
#[no_mangle]
pub unsafe extern "C" fn StopFollowing(ent: *mut gentity_t) {
    (*(*ent).client).ps.persistant[PERS_TEAM as usize] = TEAM_SPECTATOR;
    (*(*ent).client).sess.sessionTeam = TEAM_SPECTATOR;
    (*(*ent).client).sess.spectatorState = SPECTATOR_FREE;
    (*(*ent).client).ps.pm_flags &= !PMF_FOLLOW;
    (*ent).r.svFlags &= !SVF_BOT;
    (*(*ent).client).ps.clientNum = ent_num(ent);
}

/*
=================
Cmd_Team_f
=================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_Team_f(ent: *mut gentity_t) {
    let oldTeam: c_int;
    let mut s: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    if trap_Argc() != 2 {
        oldTeam = (*(*ent).client).sess.sessionTeam;
        match oldTeam {
            TEAM_BLUE => trap_SendServerCommand(ent_num(ent), c!("print \"Blue team\n\"")),
            TEAM_RED => trap_SendServerCommand(ent_num(ent), c!("print \"Red team\n\"")),
            TEAM_FREE => trap_SendServerCommand(ent_num(ent), c!("print \"Free team\n\"")),
            TEAM_SPECTATOR => trap_SendServerCommand(ent_num(ent), c!("print \"Spectator team\n\"")),
            _ => {}
        }
        return;
    }

    if (*(*ent).client).switchTeamTime > level.time {
        trap_SendServerCommand(ent_num(ent), c!("print \"May not switch teams more than once per 5 seconds.\n\""));
        return;
    }

    // if they are playing a tournement game, count as a loss
    if (g_gametype.integer == GT_TOURNAMENT) && (*(*ent).client).sess.sessionTeam == TEAM_FREE {
        (*(*ent).client).sess.losses = (*(*ent).client).sess.losses.wrapping_add(1);
    }

    trap_Argv(1, s.as_mut_ptr(), size_of_val(&s) as c_int);

    SetTeam(ent, s.as_mut_ptr());

    (*(*ent).client).switchTeamTime = level.time.wrapping_add(5000);
}

/*
=================
Cmd_Follow_f
=================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_Follow_f(ent: *mut gentity_t) {
    let i: c_int;
    let mut arg: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    if trap_Argc() != 2 {
        if (*(*ent).client).sess.spectatorState == SPECTATOR_FOLLOW {
            StopFollowing(ent);
        }
        return;
    }

    trap_Argv(1, arg.as_mut_ptr(), size_of_val(&arg) as c_int);
    i = ClientNumberFromString(ent, arg.as_mut_ptr());
    if i == -1 {
        return;
    }

    // can't follow self
    if level.clients.offset(i as isize) == (*ent).client {
        return;
    }

    // can't follow another spectator
    if (*level.clients.offset(i as isize)).sess.sessionTeam == TEAM_SPECTATOR {
        return;
    }

    // if they are playing a tournement game, count as a loss
    if (g_gametype.integer == GT_TOURNAMENT) && (*(*ent).client).sess.sessionTeam == TEAM_FREE {
        (*(*ent).client).sess.losses = (*(*ent).client).sess.losses.wrapping_add(1);
    }

    // first set them to spectator
    if (*(*ent).client).sess.sessionTeam != TEAM_SPECTATOR {
        SetTeam(ent, c!("spectator") as *mut c_char);
    }

    (*(*ent).client).sess.spectatorState = SPECTATOR_FOLLOW;
    (*(*ent).client).sess.spectatorClient = i;
}

/*
=================
Cmd_FollowCycle_f
=================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_FollowCycle_f(ent: *mut gentity_t, dir: c_int) {
    let mut clientnum: c_int;
    let original: c_int;

    // if they are playing a tournement game, count as a loss
    if (g_gametype.integer == GT_TOURNAMENT) && (*(*ent).client).sess.sessionTeam == TEAM_FREE {
        (*(*ent).client).sess.losses = (*(*ent).client).sess.losses.wrapping_add(1);
    }
    // first set them to spectator
    if (*(*ent).client).sess.spectatorState == SPECTATOR_NOT {
        SetTeam(ent, c!("spectator") as *mut c_char);
    }

    if dir != 1 && dir != -1 {
        G_Error(c!("Cmd_FollowCycle_f: bad dir %i"), dir);
    }

    clientnum = (*(*ent).client).sess.spectatorClient;
    original = clientnum;
    loop {
        clientnum = clientnum.wrapping_add(dir);
        if clientnum >= level.maxclients {
            clientnum = 0;
        }
        if clientnum < 0 {
            clientnum = level.maxclients - 1;
        }

        // can only follow connected clients
        // can't follow another spectator
        if (*level.clients.offset(clientnum as isize)).pers.connected == CON_CONNECTED
            && (*level.clients.offset(clientnum as isize)).sess.sessionTeam != TEAM_SPECTATOR
        {
            // this is good, we can use it
            (*(*ent).client).sess.spectatorClient = clientnum;
            (*(*ent).client).sess.spectatorState = SPECTATOR_FOLLOW;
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

unsafe fn G_SayTo(
    ent: *mut gentity_t,
    other: *mut gentity_t,
    mode: c_int,
    color: c_int,
    name: *const c_char,
    message: *const c_char,
) {
    if other.is_null() {
        return;
    }
    if (*other).inuse == 0 {
        return;
    }
    if (*other).client.is_null() {
        return;
    }
    if (*(*other).client).pers.connected != CON_CONNECTED {
        return;
    }
    if mode == SAY_TEAM && OnSameTeam(ent, other) == 0 {
        return;
    }
    // no chatting to players in tournements
    if (g_gametype.integer == GT_TOURNAMENT)
        && (*(*other).client).sess.sessionTeam == TEAM_FREE
        && (*(*ent).client).sess.sessionTeam != TEAM_FREE
    {
        return;
    }

    trap_SendServerCommand(
        ent_num(other),
        va(
            c!("%s \"%s%c%c%s\""),
            if mode == SAY_TEAM { c!("tchat") } else { c!("chat") },
            name,
            Q_COLOR_ESCAPE as c_int,
            color,
            message,
        ),
    );
}

// #define EC		"\x19"

#[no_mangle]
pub unsafe extern "C" fn G_Say(ent: *mut gentity_t, target: *mut gentity_t, mut mode: c_int, chatText: *const c_char) {
    let mut j: c_int;
    let mut other: *mut gentity_t;
    let color: c_int;
    let mut name: [c_char; 64] = [0; 64];
    // don't let text be too long for malicious reasons
    let mut text: [c_char; MAX_SAY_TEXT as usize] = [0; MAX_SAY_TEXT as usize];
    let mut location: [c_char; 64] = [0; 64];
    let netname = (*(*ent).client).pers.netname.as_ptr();

    if g_gametype.integer < GT_TEAM && mode == SAY_TEAM {
        mode = SAY_ALL;
    }

    match mode {
        SAY_TEAM => {
            G_LogPrintf(c!("sayteam: %s: %s\n"), netname, chatText);
            if Team_GetLocationMsg(ent, location.as_mut_ptr(), size_of_val(&location) as c_int) != 0 {
                Com_sprintf(
                    name.as_mut_ptr(),
                    size_of_val(&name) as c_int,
                    c!("\x19(%s%c%c\x19) (%s)\x19: "),
                    netname,
                    Q_COLOR_ESCAPE as c_int,
                    COLOR_WHITE as c_int,
                    location.as_ptr(),
                );
            } else {
                Com_sprintf(
                    name.as_mut_ptr(),
                    size_of_val(&name) as c_int,
                    c!("\x19(%s%c%c\x19)\x19: "),
                    netname,
                    Q_COLOR_ESCAPE as c_int,
                    COLOR_WHITE as c_int,
                );
            }
            color = COLOR_CYAN as c_int;
        }
        SAY_TELL => {
            // (the C reads target->client without a check; see the module comment)
            if !target.is_null()
                && g_gametype.integer >= GT_TEAM
                && !(*target).client.is_null()
                && (*(*target).client).sess.sessionTeam == (*(*ent).client).sess.sessionTeam
                && Team_GetLocationMsg(ent, location.as_mut_ptr(), size_of_val(&location) as c_int) != 0
            {
                Com_sprintf(
                    name.as_mut_ptr(),
                    size_of_val(&name) as c_int,
                    c!("\x19[%s%c%c\x19] (%s)\x19: "),
                    netname,
                    Q_COLOR_ESCAPE as c_int,
                    COLOR_WHITE as c_int,
                    location.as_ptr(),
                );
            } else {
                Com_sprintf(
                    name.as_mut_ptr(),
                    size_of_val(&name) as c_int,
                    c!("\x19[%s%c%c\x19]\x19: "),
                    netname,
                    Q_COLOR_ESCAPE as c_int,
                    COLOR_WHITE as c_int,
                );
            }
            color = COLOR_MAGENTA as c_int;
        }
        _ => {
            // default: SAY_ALL
            G_LogPrintf(c!("say: %s: %s\n"), netname, chatText);
            Com_sprintf(
                name.as_mut_ptr(),
                size_of_val(&name) as c_int,
                c!("%s%c%c\x19: "),
                netname,
                Q_COLOR_ESCAPE as c_int,
                COLOR_WHITE as c_int,
            );
            color = COLOR_GREEN as c_int;
        }
    }

    Q_strncpyz(text.as_mut_ptr(), chatText, size_of_val(&text) as c_int);

    if !target.is_null() {
        G_SayTo(ent, target, mode, color, name.as_ptr(), text.as_ptr());
        return;
    }

    // echo the text to the console
    if g_dedicated.integer != 0 {
        G_Printf(c!("%s%s\n"), name.as_ptr(), text.as_ptr());
    }

    // send it to all the apropriate clients
    j = 0;
    while j < level.maxclients {
        other = g_ent(j);
        G_SayTo(ent, other, mode, color, name.as_ptr(), text.as_ptr());
        j += 1;
    }
}

/*
==================
Cmd_Say_f
==================
*/
unsafe fn Cmd_Say_f(ent: *mut gentity_t, mode: c_int, arg0: qboolean) {
    let p: *mut c_char;

    if trap_Argc() < 2 && arg0 == 0 {
        return;
    }

    if arg0 != 0 {
        p = ConcatArgs(0);
    } else {
        p = ConcatArgs(1);
    }

    G_Say(ent, null_mut(), mode, p);
}

/*
==================
Cmd_Tell_f
==================
*/
unsafe fn Cmd_Tell_f(ent: *mut gentity_t) {
    let targetNum: c_int;
    let target: *mut gentity_t;
    let p: *mut c_char;
    let mut arg: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    if trap_Argc() < 2 {
        return;
    }

    trap_Argv(1, arg.as_mut_ptr(), size_of_val(&arg) as c_int);
    targetNum = atoi(arg.as_ptr());
    if targetNum < 0 || targetNum >= level.maxclients {
        return;
    }

    target = g_ent(targetNum);
    if target.is_null() || (*target).inuse == 0 || (*target).client.is_null() {
        return;
    }

    p = ConcatArgs(2);

    G_LogPrintf(
        c!("tell: %s to %s: %s\n"),
        (*(*ent).client).pers.netname.as_ptr(),
        (*(*target).client).pers.netname.as_ptr(),
        p,
    );
    G_Say(ent, target, SAY_TELL, p);
    // don't tell to the player self if it was already directed to this player
    // also don't send the chat back to a bot
    if ent != target && ((*ent).r.svFlags & SVF_BOT) == 0 {
        G_Say(ent, ent, SAY_TELL, p);
    }
}

unsafe fn G_VoiceTo(ent: *mut gentity_t, other: *mut gentity_t, mode: c_int, id: *const c_char, voiceonly: qboolean) {
    let color: c_int;
    let cmd: *const c_char;

    if other.is_null() {
        return;
    }
    if (*other).inuse == 0 {
        return;
    }
    if (*other).client.is_null() {
        return;
    }
    if mode == SAY_TEAM && OnSameTeam(ent, other) == 0 {
        return;
    }
    // no chatting to players in tournements
    if g_gametype.integer == GT_TOURNAMENT {
        return;
    }

    if mode == SAY_TEAM {
        color = COLOR_CYAN as c_int;
        cmd = c!("vtchat");
    } else if mode == SAY_TELL {
        color = COLOR_MAGENTA as c_int;
        cmd = c!("vtell");
    } else {
        color = COLOR_GREEN as c_int;
        cmd = c!("vchat");
    }

    trap_SendServerCommand(
        ent_num(other),
        va(c!("%s %d %d %d %s"), cmd, voiceonly, (*ent).s.number, color, id),
    );
}

#[no_mangle]
pub unsafe extern "C" fn G_Voice(
    ent: *mut gentity_t,
    target: *mut gentity_t,
    mut mode: c_int,
    id: *const c_char,
    voiceonly: qboolean,
) {
    let mut j: c_int;
    let mut other: *mut gentity_t;

    if g_gametype.integer < GT_TEAM && mode == SAY_TEAM {
        mode = SAY_ALL;
    }

    if !target.is_null() {
        G_VoiceTo(ent, target, mode, id, voiceonly);
        return;
    }

    // echo the text to the console
    if g_dedicated.integer != 0 {
        G_Printf(c!("voice: %s %s\n"), (*(*ent).client).pers.netname.as_ptr(), id);
    }

    // send it to all the apropriate clients
    j = 0;
    while j < level.maxclients {
        other = g_ent(j);
        G_VoiceTo(ent, other, mode, id, voiceonly);
        j += 1;
    }
}

/*
==================
Cmd_Voice_f
==================
*/
unsafe fn Cmd_Voice_f(ent: *mut gentity_t, mode: c_int, arg0: qboolean, voiceonly: qboolean) {
    let p: *mut c_char;

    if trap_Argc() < 2 && arg0 == 0 {
        return;
    }

    if arg0 != 0 {
        p = ConcatArgs(0);
    } else {
        p = ConcatArgs(1);
    }

    G_Voice(ent, null_mut(), mode, p, voiceonly);
}

/*
==================
Cmd_VoiceTell_f
==================
*/
unsafe fn Cmd_VoiceTell_f(ent: *mut gentity_t, voiceonly: qboolean) {
    let targetNum: c_int;
    let target: *mut gentity_t;
    let id: *mut c_char;
    let mut arg: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    if trap_Argc() < 2 {
        return;
    }

    trap_Argv(1, arg.as_mut_ptr(), size_of_val(&arg) as c_int);
    targetNum = atoi(arg.as_ptr());
    if targetNum < 0 || targetNum >= level.maxclients {
        return;
    }

    target = g_ent(targetNum);
    if target.is_null() || (*target).inuse == 0 || (*target).client.is_null() {
        return;
    }

    id = ConcatArgs(2);

    G_LogPrintf(
        c!("vtell: %s to %s: %s\n"),
        (*(*ent).client).pers.netname.as_ptr(),
        (*(*target).client).pers.netname.as_ptr(),
        id,
    );
    G_Voice(ent, target, SAY_TELL, id, voiceonly);
    // don't tell to the player self if it was already directed to this player
    // also don't send the chat back to a bot
    if ent != target && ((*ent).r.svFlags & SVF_BOT) == 0 {
        G_Voice(ent, ent, SAY_TELL, id, voiceonly);
    }
}

/*
==================
Cmd_VoiceTaunt_f
==================
*/
unsafe fn Cmd_VoiceTaunt_f(ent: *mut gentity_t) {
    let mut who: *mut gentity_t;

    if (*ent).client.is_null() {
        return;
    }

    // insult someone who just killed you
    if !(*ent).enemy.is_null()
        && !(*(*ent).enemy).client.is_null()
        && (*(*(*ent).enemy).client).lastkilled_client == (*ent).s.number
    {
        // i am a dead corpse
        if ((*(*ent).enemy).r.svFlags & SVF_BOT) == 0 {
            G_Voice(ent, (*ent).enemy, SAY_TELL, VOICECHAT_DEATHINSULT, qfalse);
        }
        if ((*ent).r.svFlags & SVF_BOT) == 0 {
            G_Voice(ent, ent, SAY_TELL, VOICECHAT_DEATHINSULT, qfalse);
        }
        (*ent).enemy = null_mut();
        return;
    }
    // insult someone you just killed
    if (*(*ent).client).lastkilled_client >= 0 && (*(*ent).client).lastkilled_client != (*ent).s.number {
        who = g_ent((*(*ent).client).lastkilled_client);
        if !(*who).client.is_null() {
            // who is the person I just killed
            if (*(*who).client).lasthurt_mod == MOD_GAUNTLET {
                if ((*who).r.svFlags & SVF_BOT) == 0 {
                    G_Voice(ent, who, SAY_TELL, VOICECHAT_KILLGAUNTLET, qfalse); // and I killed them with a gauntlet
                }
                if ((*ent).r.svFlags & SVF_BOT) == 0 {
                    G_Voice(ent, ent, SAY_TELL, VOICECHAT_KILLGAUNTLET, qfalse);
                }
            } else {
                if ((*who).r.svFlags & SVF_BOT) == 0 {
                    G_Voice(ent, who, SAY_TELL, VOICECHAT_KILLINSULT, qfalse); // and I killed them with something else
                }
                if ((*ent).r.svFlags & SVF_BOT) == 0 {
                    G_Voice(ent, ent, SAY_TELL, VOICECHAT_KILLINSULT, qfalse);
                }
            }
            (*(*ent).client).lastkilled_client = -1;
            return;
        }
    }

    if g_gametype.integer >= GT_TEAM {
        // praise a team mate who just got a reward
        for i in 0..MAX_CLIENTS {
            who = g_ent(i);
            if !(*who).client.is_null()
                && who != ent
                && (*(*who).client).sess.sessionTeam == (*(*ent).client).sess.sessionTeam
            {
                if (*(*who).client).rewardTime > level.time {
                    if ((*who).r.svFlags & SVF_BOT) == 0 {
                        G_Voice(ent, who, SAY_TELL, VOICECHAT_PRAISE, qfalse);
                    }
                    if ((*ent).r.svFlags & SVF_BOT) == 0 {
                        G_Voice(ent, ent, SAY_TELL, VOICECHAT_PRAISE, qfalse);
                    }
                    return;
                }
            }
        }
    }

    // just say something
    G_Voice(ent, null_mut(), SAY_ALL, VOICECHAT_TAUNT, qfalse);
}

const gc_orders: [*const c_char; 7] = [
    c!("hold your position"),
    c!("hold this position"),
    c!("come here"),
    c!("cover me"),
    c!("guard location"),
    c!("search and destroy"),
    c!("report"),
];

#[no_mangle]
pub unsafe extern "C" fn Cmd_GameCommand_f(ent: *mut gentity_t) {
    let player: c_int;
    let order: c_int;
    let mut str: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    trap_Argv(1, str.as_mut_ptr(), size_of_val(&str) as c_int);
    player = atoi(str.as_ptr());
    trap_Argv(2, str.as_mut_ptr(), size_of_val(&str) as c_int);
    order = atoi(str.as_ptr());

    if player < 0 || player >= MAX_CLIENTS {
        return;
    }
    // the C tests `order > 7` and reads gc_orders[7] (see the module comment)
    if order < 0 || order as usize >= gc_orders.len() {
        return;
    }
    G_Say(ent, g_ent(player), SAY_TELL, gc_orders[order as usize]);
    G_Say(ent, ent, SAY_TELL, gc_orders[order as usize]);
}

/*
==================
Cmd_Where_f
==================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_Where_f(ent: *mut gentity_t) {
    trap_SendServerCommand(ent_num(ent), va(c!("print \"%s\n\""), vtos((*ent).s.origin.as_ptr())));
}

const gameNames: [*const c_char; 8] = [
    c!("Free For All"),
    c!("Tournament"),
    c!("Single Player"),
    c!("Team Deathmatch"),
    c!("Capture the Flag"),
    c!("One Flag CTF"),
    c!("Overload"),
    c!("Harvester"),
];

/*
==================
Cmd_CallVote_f
==================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_CallVote_f(ent: *mut gentity_t) {
    let mut i: c_int;
    let mut arg1: [c_char; MAX_STRING_TOKENS as usize] = [0; MAX_STRING_TOKENS as usize];
    let mut arg2: [c_char; MAX_STRING_TOKENS as usize] = [0; MAX_STRING_TOKENS as usize];
    let arg1_p = arg1.as_mut_ptr();
    let arg2_p = arg2.as_mut_ptr();
    let voteString = addr_of_mut!(level.voteString) as *mut c_char;
    let voteDisplayString = addr_of_mut!(level.voteDisplayString) as *mut c_char;
    let voteString_size = size_of_val(&level.voteString) as c_int;
    let voteDisplayString_size = size_of_val(&level.voteDisplayString) as c_int;

    if g_allowVote.integer == 0 {
        trap_SendServerCommand(ent_num(ent), c!("print \"Voting not allowed here.\n\""));
        return;
    }

    if level.voteTime != 0 {
        trap_SendServerCommand(ent_num(ent), c!("print \"A vote is already in progress.\n\""));
        return;
    }
    if (*(*ent).client).pers.voteCount >= MAX_VOTE_COUNT {
        trap_SendServerCommand(ent_num(ent), c!("print \"You have called the maximum number of votes.\n\""));
        return;
    }
    if (*(*ent).client).sess.sessionTeam == TEAM_SPECTATOR {
        trap_SendServerCommand(ent_num(ent), c!("print \"Not allowed to call a vote as spectator.\n\""));
        return;
    }

    // make sure it is a valid command to vote on
    trap_Argv(1, arg1_p, size_of_val(&arg1) as c_int);
    trap_Argv(2, arg2_p, size_of_val(&arg2) as c_int);

    if !strchr(arg1_p, b';' as c_int).is_null() || !strchr(arg2_p, b';' as c_int).is_null() {
        trap_SendServerCommand(ent_num(ent), c!("print \"Invalid vote string.\n\""));
        return;
    }

    if Q_stricmp(arg1_p, c!("map_restart")) == 0 {
    } else if Q_stricmp(arg1_p, c!("nextmap")) == 0 {
    } else if Q_stricmp(arg1_p, c!("map")) == 0 {
    } else if Q_stricmp(arg1_p, c!("g_gametype")) == 0 {
    } else if Q_stricmp(arg1_p, c!("kick")) == 0 {
    } else if Q_stricmp(arg1_p, c!("clientkick")) == 0 {
    } else if Q_stricmp(arg1_p, c!("g_doWarmup")) == 0 {
    } else if Q_stricmp(arg1_p, c!("timelimit")) == 0 {
    } else if Q_stricmp(arg1_p, c!("fraglimit")) == 0 {
    } else {
        trap_SendServerCommand(ent_num(ent), c!("print \"Invalid vote string.\n\""));
        trap_SendServerCommand(ent_num(ent), c!("print \"Vote commands are: map_restart, nextmap, map <mapname>, g_gametype <n>, kick <player>, clientkick <clientnum>, g_doWarmup, timelimit <time>, fraglimit <frags>.\n\""));
        return;
    }

    // if there is still a vote to be executed
    if level.voteExecuteTime != 0 {
        level.voteExecuteTime = 0;
        trap_SendConsoleCommand(EXEC_APPEND, va(c!("%s\n"), voteString));
    }

    // special case for g_gametype, check for bad values
    if Q_stricmp(arg1_p, c!("g_gametype")) == 0 {
        i = atoi(arg2_p);
        if i == GT_SINGLE_PLAYER || i < GT_FFA || i >= GT_MAX_GAME_TYPE {
            trap_SendServerCommand(ent_num(ent), c!("print \"Invalid gametype.\n\""));
            return;
        }

        Com_sprintf(voteString, voteString_size, c!("%s %d"), arg1_p, i);
        Com_sprintf(voteDisplayString, voteDisplayString_size, c!("%s %s"), arg1_p, gameNames[i as usize]);
    } else if Q_stricmp(arg1_p, c!("map")) == 0 {
        // special case for map changes, we want to reset the nextmap setting
        // this allows a player to change maps, but not upset the map rotation
        let mut s: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

        trap_Cvar_VariableStringBuffer(c!("nextmap"), s.as_mut_ptr(), size_of_val(&s) as c_int);
        if s[0] != 0 {
            Com_sprintf(voteString, voteString_size, c!("%s %s; set nextmap \"%s\""), arg1_p, arg2_p, s.as_ptr());
        } else {
            Com_sprintf(voteString, voteString_size, c!("%s %s"), arg1_p, arg2_p);
        }
        Com_sprintf(voteDisplayString, voteDisplayString_size, c!("%s"), voteString);
    } else if Q_stricmp(arg1_p, c!("nextmap")) == 0 {
        let mut s: [c_char; MAX_STRING_CHARS as usize] = [0; MAX_STRING_CHARS as usize];

        trap_Cvar_VariableStringBuffer(c!("nextmap"), s.as_mut_ptr(), size_of_val(&s) as c_int);
        if s[0] == 0 {
            trap_SendServerCommand(ent_num(ent), c!("print \"nextmap not set.\n\""));
            return;
        }
        Com_sprintf(voteString, voteString_size, c!("vstr nextmap"));
        Com_sprintf(voteDisplayString, voteDisplayString_size, c!("%s"), voteString);
    } else {
        Com_sprintf(voteString, voteString_size, c!("%s \"%s\""), arg1_p, arg2_p);
        Com_sprintf(voteDisplayString, voteDisplayString_size, c!("%s"), voteString);
    }

    trap_SendServerCommand(-1, va(c!("print \"%s called a vote.\n\""), (*(*ent).client).pers.netname.as_ptr()));

    // start the voting, the caller autoamtically votes yes
    level.voteTime = level.time;
    level.voteYes = 1;
    level.voteNo = 0;

    i = 0;
    while i < level.maxclients {
        (*level.clients.offset(i as isize)).ps.eFlags &= !EF_VOTED;
        i += 1;
    }
    (*(*ent).client).ps.eFlags |= EF_VOTED;

    trap_SetConfigstring(CS_VOTE_TIME, va(c!("%i"), level.voteTime));
    trap_SetConfigstring(CS_VOTE_STRING, voteDisplayString);
    trap_SetConfigstring(CS_VOTE_YES, va(c!("%i"), level.voteYes));
    trap_SetConfigstring(CS_VOTE_NO, va(c!("%i"), level.voteNo));
}

/*
==================
Cmd_Vote_f
==================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_Vote_f(ent: *mut gentity_t) {
    let mut msg: [c_char; 64] = [0; 64];

    if level.voteTime == 0 {
        trap_SendServerCommand(ent_num(ent), c!("print \"No vote in progress.\n\""));
        return;
    }
    if (*(*ent).client).ps.eFlags & EF_VOTED != 0 {
        trap_SendServerCommand(ent_num(ent), c!("print \"Vote already cast.\n\""));
        return;
    }
    if (*(*ent).client).sess.sessionTeam == TEAM_SPECTATOR {
        trap_SendServerCommand(ent_num(ent), c!("print \"Not allowed to vote as spectator.\n\""));
        return;
    }

    trap_SendServerCommand(ent_num(ent), c!("print \"Vote cast.\n\""));

    (*(*ent).client).ps.eFlags |= EF_VOTED;

    trap_Argv(1, msg.as_mut_ptr(), size_of_val(&msg) as c_int);

    if msg[0] == b'y' as c_char || msg[1] == b'Y' as c_char || msg[1] == b'1' as c_char {
        level.voteYes = level.voteYes.wrapping_add(1);
        trap_SetConfigstring(CS_VOTE_YES, va(c!("%i"), level.voteYes));
    } else {
        level.voteNo = level.voteNo.wrapping_add(1);
        trap_SetConfigstring(CS_VOTE_NO, va(c!("%i"), level.voteNo));
    }

    // a majority will be determined in CheckVote, which will also account
    // for players entering or leaving
}

/*
==================
Cmd_CallTeamVote_f
==================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_CallTeamVote_f(ent: *mut gentity_t) {
    let mut i: c_int;
    let team: c_int;
    let cs_offset: c_int;
    let mut arg1: [c_char; MAX_STRING_TOKENS as usize] = [0; MAX_STRING_TOKENS as usize];
    let mut arg2: [c_char; MAX_STRING_TOKENS as usize] = [0; MAX_STRING_TOKENS as usize];
    let arg1_p = arg1.as_mut_ptr();
    let arg2_p = arg2.as_mut_ptr();
    let arg2_size = MAX_STRING_TOKENS as usize;

    team = (*(*ent).client).sess.sessionTeam;
    if team == TEAM_RED {
        cs_offset = 0;
    } else if team == TEAM_BLUE {
        cs_offset = 1;
    } else {
        return;
    }
    let co = cs_offset as usize;

    if g_allowVote.integer == 0 {
        trap_SendServerCommand(ent_num(ent), c!("print \"Voting not allowed here.\n\""));
        return;
    }

    if level.teamVoteTime[co] != 0 {
        trap_SendServerCommand(ent_num(ent), c!("print \"A team vote is already in progress.\n\""));
        return;
    }
    if (*(*ent).client).pers.teamVoteCount >= MAX_VOTE_COUNT {
        trap_SendServerCommand(ent_num(ent), c!("print \"You have called the maximum number of team votes.\n\""));
        return;
    }
    if (*(*ent).client).sess.sessionTeam == TEAM_SPECTATOR {
        trap_SendServerCommand(ent_num(ent), c!("print \"Not allowed to call a vote as spectator.\n\""));
        return;
    }

    // make sure it is a valid command to vote on
    trap_Argv(1, arg1_p, size_of_val(&arg1) as c_int);
    arg2[0] = 0;
    i = 2;
    while i < trap_Argc() {
        if i > 2 {
            // the C appends even when arg2 is full (see the module comment)
            if strlen(arg2_p) + 1 < arg2_size {
                strcat(arg2_p, c!(" "));
            }
        }
        let l = strlen(arg2_p);
        trap_Argv(i, arg2_p.add(l), (arg2_size - l) as c_int);
        i += 1;
    }

    if !strchr(arg1_p, b';' as c_int).is_null() || !strchr(arg2_p, b';' as c_int).is_null() {
        trap_SendServerCommand(ent_num(ent), c!("print \"Invalid vote string.\n\""));
        return;
    }

    if Q_stricmp(arg1_p, c!("leader")) == 0 {
        let mut netname: [c_char; MAX_NETNAME as usize] = [0; MAX_NETNAME as usize];
        let mut leader: [c_char; MAX_NETNAME as usize] = [0; MAX_NETNAME as usize];

        if arg2[0] == 0 {
            i = (*(*ent).client).ps.clientNum;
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
                i = atoi(arg2_p);
                if i < 0 || i >= level.maxclients {
                    trap_SendServerCommand(ent_num(ent), va(c!("print \"Bad client slot: %i\n\""), i));
                    return;
                }

                if (*g_ent(i)).inuse == 0 {
                    trap_SendServerCommand(ent_num(ent), va(c!("print \"Client %i is not active\n\""), i));
                    return;
                }
            } else {
                Q_strncpyz(leader.as_mut_ptr(), arg2_p, size_of_val(&leader) as c_int);
                Q_CleanStr(leader.as_mut_ptr());
                i = 0;
                while i < level.maxclients {
                    let cl = level.clients.offset(i as isize);
                    if (*cl).pers.connected == CON_DISCONNECTED {
                        i += 1;
                        continue;
                    }
                    if (*cl).sess.sessionTeam != team {
                        i += 1;
                        continue;
                    }
                    Q_strncpyz(netname.as_mut_ptr(), (*cl).pers.netname.as_ptr(), size_of_val(&netname) as c_int);
                    Q_CleanStr(netname.as_mut_ptr());
                    if Q_stricmp(netname.as_ptr(), leader.as_ptr()) == 0 {
                        break;
                    }
                    i += 1;
                }
                if i >= level.maxclients {
                    trap_SendServerCommand(ent_num(ent), va(c!("print \"%s is not a valid player on your team.\n\""), arg2_p));
                    return;
                }
            }
        }
        Com_sprintf(arg2_p, size_of_val(&arg2) as c_int, c!("%d"), i);
    } else {
        trap_SendServerCommand(ent_num(ent), c!("print \"Invalid vote string.\n\""));
        trap_SendServerCommand(ent_num(ent), c!("print \"Team vote commands are: leader <player>.\n\""));
        return;
    }

    Com_sprintf(
        addr_of_mut!(level.teamVoteString[co]) as *mut c_char,
        size_of_val(&level.teamVoteString[co]) as c_int,
        c!("%s %s"),
        arg1_p,
        arg2_p,
    );

    i = 0;
    while i < level.maxclients {
        let cl = level.clients.offset(i as isize);
        if (*cl).pers.connected != CON_DISCONNECTED && (*cl).sess.sessionTeam == team {
            trap_SendServerCommand(i, va(c!("print \"%s called a team vote.\n\""), (*(*ent).client).pers.netname.as_ptr()));
        }
        i += 1;
    }

    // start the voting, the caller autoamtically votes yes
    level.teamVoteTime[co] = level.time;
    level.teamVoteYes[co] = 1;
    level.teamVoteNo[co] = 0;

    i = 0;
    while i < level.maxclients {
        if (*level.clients.offset(i as isize)).sess.sessionTeam == team {
            (*level.clients.offset(i as isize)).ps.eFlags &= !EF_TEAMVOTED;
        }
        i += 1;
    }
    (*(*ent).client).ps.eFlags |= EF_TEAMVOTED;

    trap_SetConfigstring(CS_TEAMVOTE_TIME + cs_offset, va(c!("%i"), level.teamVoteTime[co]));
    trap_SetConfigstring(CS_TEAMVOTE_STRING + cs_offset, addr_of!(level.teamVoteString[co]) as *const c_char);
    trap_SetConfigstring(CS_TEAMVOTE_YES + cs_offset, va(c!("%i"), level.teamVoteYes[co]));
    trap_SetConfigstring(CS_TEAMVOTE_NO + cs_offset, va(c!("%i"), level.teamVoteNo[co]));
}

/*
==================
Cmd_TeamVote_f
==================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_TeamVote_f(ent: *mut gentity_t) {
    let team: c_int;
    let cs_offset: c_int;
    let mut msg: [c_char; 64] = [0; 64];

    team = (*(*ent).client).sess.sessionTeam;
    if team == TEAM_RED {
        cs_offset = 0;
    } else if team == TEAM_BLUE {
        cs_offset = 1;
    } else {
        return;
    }
    let co = cs_offset as usize;

    if level.teamVoteTime[co] == 0 {
        trap_SendServerCommand(ent_num(ent), c!("print \"No team vote in progress.\n\""));
        return;
    }
    if (*(*ent).client).ps.eFlags & EF_TEAMVOTED != 0 {
        trap_SendServerCommand(ent_num(ent), c!("print \"Team vote already cast.\n\""));
        return;
    }
    if (*(*ent).client).sess.sessionTeam == TEAM_SPECTATOR {
        trap_SendServerCommand(ent_num(ent), c!("print \"Not allowed to vote as spectator.\n\""));
        return;
    }

    trap_SendServerCommand(ent_num(ent), c!("print \"Team vote cast.\n\""));

    (*(*ent).client).ps.eFlags |= EF_TEAMVOTED;

    trap_Argv(1, msg.as_mut_ptr(), size_of_val(&msg) as c_int);

    if msg[0] == b'y' as c_char || msg[1] == b'Y' as c_char || msg[1] == b'1' as c_char {
        level.teamVoteYes[co] = level.teamVoteYes[co].wrapping_add(1);
        trap_SetConfigstring(CS_TEAMVOTE_YES + cs_offset, va(c!("%i"), level.teamVoteYes[co]));
    } else {
        level.teamVoteNo[co] = level.teamVoteNo[co].wrapping_add(1);
        trap_SetConfigstring(CS_TEAMVOTE_NO + cs_offset, va(c!("%i"), level.teamVoteNo[co]));
    }

    // a majority will be determined in TeamCheckVote, which will also account
    // for players entering or leaving
}

/*
=================
Cmd_SetViewpos_f
=================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_SetViewpos_f(ent: *mut gentity_t) {
    let mut origin: vec3_t = [0.0; 3];
    let mut angles: vec3_t = [0.0; 3];
    let mut buffer: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];

    if g_cheats.integer == 0 {
        trap_SendServerCommand(ent_num(ent), va(c!("print \"Cheats are not enabled on this server.\n\"")));
        return;
    }
    if trap_Argc() != 5 {
        trap_SendServerCommand(ent_num(ent), va(c!("print \"usage: setviewpos x y z yaw\n\"")));
        return;
    }

    VectorClear(angles.as_mut_ptr());
    for i in 0..3 {
        trap_Argv(i + 1, buffer.as_mut_ptr(), size_of_val(&buffer) as c_int);
        origin[i as usize] = atof(buffer.as_ptr()) as f32;
    }

    trap_Argv(4, buffer.as_mut_ptr(), size_of_val(&buffer) as c_int);
    angles[YAW] = atof(buffer.as_ptr()) as f32;

    TeleportPlayer(ent, origin.as_mut_ptr(), angles.as_mut_ptr());
}

/*
=================
Cmd_Stats_f
=================
*/
#[no_mangle]
pub unsafe extern "C" fn Cmd_Stats_f(_ent: *mut gentity_t) {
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
#[no_mangle]
pub unsafe extern "C" fn ClientCommand(clientNum: c_int) {
    let ent: *mut gentity_t;
    let mut cmd_: [c_char; MAX_TOKEN_CHARS as usize] = [0; MAX_TOKEN_CHARS as usize];
    let cmd = cmd_.as_mut_ptr();

    ent = g_ent(clientNum);
    if (*ent).client.is_null() {
        return; // not fully in game yet
    }

    trap_Argv(0, cmd, size_of_val(&cmd_) as c_int);

    if Q_stricmp(cmd, c!("say")) == 0 {
        Cmd_Say_f(ent, SAY_ALL, qfalse);
        return;
    }
    if Q_stricmp(cmd, c!("say_team")) == 0 {
        Cmd_Say_f(ent, SAY_TEAM, qfalse);
        return;
    }
    if Q_stricmp(cmd, c!("tell")) == 0 {
        Cmd_Tell_f(ent);
        return;
    }
    if Q_stricmp(cmd, c!("vsay")) == 0 {
        Cmd_Voice_f(ent, SAY_ALL, qfalse, qfalse);
        return;
    }
    if Q_stricmp(cmd, c!("vsay_team")) == 0 {
        Cmd_Voice_f(ent, SAY_TEAM, qfalse, qfalse);
        return;
    }
    if Q_stricmp(cmd, c!("vtell")) == 0 {
        Cmd_VoiceTell_f(ent, qfalse);
        return;
    }
    if Q_stricmp(cmd, c!("vosay")) == 0 {
        Cmd_Voice_f(ent, SAY_ALL, qfalse, qtrue);
        return;
    }
    if Q_stricmp(cmd, c!("vosay_team")) == 0 {
        Cmd_Voice_f(ent, SAY_TEAM, qfalse, qtrue);
        return;
    }
    if Q_stricmp(cmd, c!("votell")) == 0 {
        Cmd_VoiceTell_f(ent, qtrue);
        return;
    }
    if Q_stricmp(cmd, c!("vtaunt")) == 0 {
        Cmd_VoiceTaunt_f(ent);
        return;
    }
    if Q_stricmp(cmd, c!("score")) == 0 {
        Cmd_Score_f(ent);
        return;
    }

    // ignore all other commands when at intermission
    if level.intermissiontime != 0 {
        Cmd_Say_f(ent, qfalse, qtrue);
        return;
    }

    if Q_stricmp(cmd, c!("give")) == 0 {
        Cmd_Give_f(ent);
    } else if Q_stricmp(cmd, c!("god")) == 0 {
        Cmd_God_f(ent);
    } else if Q_stricmp(cmd, c!("notarget")) == 0 {
        Cmd_Notarget_f(ent);
    } else if Q_stricmp(cmd, c!("noclip")) == 0 {
        Cmd_Noclip_f(ent);
    } else if Q_stricmp(cmd, c!("kill")) == 0 {
        Cmd_Kill_f(ent);
    } else if Q_stricmp(cmd, c!("teamtask")) == 0 {
        Cmd_TeamTask_f(ent);
    } else if Q_stricmp(cmd, c!("levelshot")) == 0 {
        Cmd_LevelShot_f(ent);
    } else if Q_stricmp(cmd, c!("follow")) == 0 {
        Cmd_Follow_f(ent);
    } else if Q_stricmp(cmd, c!("follownext")) == 0 {
        Cmd_FollowCycle_f(ent, 1);
    } else if Q_stricmp(cmd, c!("followprev")) == 0 {
        Cmd_FollowCycle_f(ent, -1);
    } else if Q_stricmp(cmd, c!("team")) == 0 {
        Cmd_Team_f(ent);
    } else if Q_stricmp(cmd, c!("where")) == 0 {
        Cmd_Where_f(ent);
    } else if Q_stricmp(cmd, c!("callvote")) == 0 {
        Cmd_CallVote_f(ent);
    } else if Q_stricmp(cmd, c!("vote")) == 0 {
        Cmd_Vote_f(ent);
    } else if Q_stricmp(cmd, c!("callteamvote")) == 0 {
        Cmd_CallTeamVote_f(ent);
    } else if Q_stricmp(cmd, c!("teamvote")) == 0 {
        Cmd_TeamVote_f(ent);
    } else if Q_stricmp(cmd, c!("gc")) == 0 {
        Cmd_GameCommand_f(ent);
    } else if Q_stricmp(cmd, c!("setviewpos")) == 0 {
        Cmd_SetViewpos_f(ent);
    } else if Q_stricmp(cmd, c!("stats")) == 0 {
        Cmd_Stats_f(ent);
    } else {
        trap_SendServerCommand(clientNum, va(c!("print \"unknown cmd %s\n\""), cmd));
    }
}
