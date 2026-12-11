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
pub unsafe fn G_WriteClientSessionData(client: *mut gclient_t, g: &mut Game) {
    let s: *const c_char;
    let var: *const c_char;

    s = va!(
        c!("%i %i %i %i %i %i %i"),
        (*client).sess.sessionTeam,
        (*client).sess.spectatorTime,
        (*client).sess.spectatorState,
        (*client).sess.spectatorClient,
        (*client).sess.wins,
        (*client).sess.losses,
        (*client).sess.teamLeader,
    );

    var = va!(c!("session%i"), client.offset_from(g.level.clients) as c_int);

    trap_Cvar_Set(cs(var), cs(s));
}

/*
================
G_ReadSessionData

Called on a reconnect
================
*/
pub unsafe fn G_ReadSessionData(client: *mut gclient_t, g: &mut Game) {
    let mut s = [0 as c_char; MAX_STRING_CHARS as usize];
    let var: *const c_char;

    // bk001205 - format
    let mut teamLeader: c_int = 0;
    let mut spectatorState: c_int = 0;
    let mut sessionTeam: c_int = 0;

    var = va!(c!("session%i"), client.offset_from(g.level.clients) as c_int);
    trap_Cvar_VariableStringBuffer(cs(var), &mut s);

    sscanf(
        s.as_ptr(),
        c!("%i %i %i %i %i %i %i"),
        &[
            &mut sessionTeam as *mut _ as *mut c_void,
            addr_of_mut!((*client).sess.spectatorTime) as *mut c_void,
            &mut spectatorState as *mut _ as *mut c_void,
            addr_of_mut!((*client).sess.spectatorClient) as *mut c_void,
            addr_of_mut!((*client).sess.wins) as *mut c_void,
            addr_of_mut!((*client).sess.losses) as *mut c_void,
            &mut teamLeader as *mut _ as *mut c_void,
        ],
    );

    // bk001205 - format issues
    (*client).sess.sessionTeam = sessionTeam as team_t;
    (*client).sess.spectatorState = spectatorState as spectatorState_t;
    (*client).sess.teamLeader = teamLeader as qboolean;
}

/*
================
G_InitSessionData

Called on a first-time connect
================
*/
pub unsafe fn G_InitSessionData(client: *mut gclient_t, userinfo: *mut c_char, g: &mut Game) {
    let sess: *mut clientSession_t;
    let value: *const c_char;

    sess = addr_of_mut!((*client).sess);

    // initial team determination
    if g.cv.g_gametype.integer >= GT_TEAM {
        if g.cv.g_teamAutoJoin.integer != 0 {
            (*sess).sessionTeam = PickTeam(-1, g);
            BroadcastTeamChange(client, -1);
        } else {
            // always spawn as spectator in team games
            (*sess).sessionTeam = TEAM_SPECTATOR;
        }
    } else {
        value = Info_ValueForKey(userinfo, c!("team"));
        if *value == b's' as c_char {
            // a willing spectator, not a waiting-in-line
            (*sess).sessionTeam = TEAM_SPECTATOR;
        } else {
            match g.cv.g_gametype.integer {
                GT_TOURNAMENT => {
                    // if the game is full, go into a waiting mode
                    if g.level.numNonSpectatorClients >= 2 {
                        (*sess).sessionTeam = TEAM_SPECTATOR;
                    } else {
                        (*sess).sessionTeam = TEAM_FREE;
                    }
                }
                // default, GT_FFA, GT_SINGLE_PLAYER
                _ => {
                    if g.cv.g_maxGameClients.integer > 0
                        && g.level.numNonSpectatorClients >= g.cv.g_maxGameClients.integer
                    {
                        (*sess).sessionTeam = TEAM_SPECTATOR;
                    } else {
                        (*sess).sessionTeam = TEAM_FREE;
                    }
                }
            }
        }
    }

    (*sess).spectatorState = SPECTATOR_FREE;
    (*sess).spectatorTime = g.level.time;

    G_WriteClientSessionData(client, g);
}

/*
==================
G_InitWorldSession

==================
*/
pub unsafe fn G_InitWorldSession(g: &mut Game) {
    let mut s = [0 as c_char; MAX_STRING_CHARS as usize];
    let gt: c_int;

    trap_Cvar_VariableStringBuffer(c"session", &mut s);
    gt = atoi(s.as_ptr());

    // if the gametype changed since the last session, don't use any
    // client sessions
    if g.cv.g_gametype.integer != gt {
        g.level.newSession = qtrue;
        g_printf!(c!("Gametype changed, clearing session data.\n"));
    }
}

/*
==================
G_WriteSessionData

==================
*/
pub unsafe fn G_WriteSessionData(g: &mut Game) {
    let mut i: c_int;

    trap_Cvar_Set(c"session", cs(va!(c!("%i"), g.cv.g_gametype.integer)));

    i = 0;
    while i < g.level.maxclients {
        if (*g.level.clients.offset(i as isize)).pers.connected == CON_CONNECTED {
            G_WriteClientSessionData(g.level.clients.offset(i as isize), g);
        }
        i += 1;
    }
}
