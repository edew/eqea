//! g_session.c: the client session data (team, spectator state, wins and
//! losses, team leader), which survives level loads and tournament
//! restarts in the cvars "session" (the gametype) and "session<n>".
//!
//! Found in the C:
//! - G_ReadSessionData scans into three locals (sessionTeam,
//!   spectatorState, teamLeader) and stores them whether or not sscanf
//!   read them, so a short or empty "session<n>" stores uninitialised
//!   values. Here the locals start at 0.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*
=======================================================================

  SESSION DATA

Session data is the only data that stays persistant across level loads
and tournament restarts.
=======================================================================
*/

/*
================
G_WriteClientSessionData

Called on game shutdown
================
*/
/// `client`: an index in g.clients
pub fn G_WriteClientSessionData(client: usize, g: &mut Game) {
    let sess = &g.clients[client].sess;
    let s = va!(
        c"%i %i %i %i %i %i %i",
        sess.sessionTeam,
        sess.spectatorTime,
        sess.spectatorState,
        sess.spectatorClient,
        sess.wins,
        sess.losses,
        sess.teamLeader,
    );

    let var = va!(c"session%i", client as c_int);

    trap_Cvar_Set(&var, &s);
}

/*
================
G_ReadSessionData

Called on a reconnect
================
*/
pub fn G_ReadSessionData(client: usize, g: &mut Game) {
    let mut s = [0 as c_char; MAX_STRING_CHARS as usize];

    // bk001205 - format
    let mut teamLeader: c_int = 0;
    let mut spectatorState: c_int = 0;
    let mut sessionTeam: c_int = 0;

    let var = va!(c"session%i", client as c_int);
    trap_Cvar_VariableStringBuffer(&var, &mut s);

    let sess = &mut g.clients[client].sess;
    sscanf(
        &cstr(&s),
        c"%i %i %i %i %i %i %i",
        &mut [
            ScanArg::Int(&mut sessionTeam),
            ScanArg::Int(&mut sess.spectatorTime),
            ScanArg::Int(&mut spectatorState),
            ScanArg::Int(&mut sess.spectatorClient),
            ScanArg::Int(&mut sess.wins),
            ScanArg::Int(&mut sess.losses),
            ScanArg::Int(&mut teamLeader),
        ],
    );

    // bk001205 - format issues
    sess.sessionTeam = sessionTeam as team_t;
    sess.spectatorState = spectatorState as spectatorState_t;
    sess.teamLeader = teamLeader as qboolean;
}

/*
================
G_InitSessionData

Called on a first-time connect
================
*/
pub fn G_InitSessionData(client: usize, userinfo: &CStr, g: &mut Game) {
    // initial team determination
    if g.cv.g_gametype.integer >= GT_TEAM {
        if g.cv.g_teamAutoJoin.integer != 0 {
            g.clients[client].sess.sessionTeam = PickTeam(-1, g);
            BroadcastTeamChange(client, -1, g);
        } else {
            // always spawn as spectator in team games
            g.clients[client].sess.sessionTeam = TEAM_SPECTATOR;
        }
    } else {
        let value = Info_ValueForKey(userinfo, c"team");
        if value.to_bytes().first() == Some(&b's') {
            // a willing spectator, not a waiting-in-line
            g.clients[client].sess.sessionTeam = TEAM_SPECTATOR;
        } else {
            match g.cv.g_gametype.integer {
                GT_TOURNAMENT => {
                    // if the game is full, go into a waiting mode
                    if g.level.numNonSpectatorClients >= 2 {
                        g.clients[client].sess.sessionTeam = TEAM_SPECTATOR;
                    } else {
                        g.clients[client].sess.sessionTeam = TEAM_FREE;
                    }
                }
                // default, GT_FFA, GT_SINGLE_PLAYER
                _ => {
                    if g.cv.g_maxGameClients.integer > 0
                        && g.level.numNonSpectatorClients >= g.cv.g_maxGameClients.integer
                    {
                        g.clients[client].sess.sessionTeam = TEAM_SPECTATOR;
                    } else {
                        g.clients[client].sess.sessionTeam = TEAM_FREE;
                    }
                }
            }
        }
    }

    let time = g.level.time;
    let sess = &mut g.clients[client].sess;
    sess.spectatorState = SPECTATOR_FREE;
    sess.spectatorTime = time;

    G_WriteClientSessionData(client, g);
}

/*
==================
G_InitWorldSession

==================
*/
pub fn G_InitWorldSession(g: &mut Game) {
    let mut s = [0 as c_char; MAX_STRING_CHARS as usize];
    let gt: c_int;

    trap_Cvar_VariableStringBuffer(c"session", &mut s);
    gt = atoi(&cstr(&s));

    // if the gametype changed since the last session, don't use any
    // client sessions
    if g.cv.g_gametype.integer != gt {
        g.level.newSession = qtrue;
        g_printf!(c"Gametype changed, clearing session data.\n");
    }
}

/*
==================
G_WriteSessionData

==================
*/
pub fn G_WriteSessionData(g: &mut Game) {
    let mut i: c_int;

    trap_Cvar_Set(c"session", &va!(c"%i", g.cv.g_gametype.integer));

    i = 0;
    while i < g.level.maxclients {
        if g.clients[i as usize].pers.connected == CON_CONNECTED {
            G_WriteClientSessionData(i as usize, g);
        }
        i += 1;
    }
}
