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
#[no_mangle]
pub unsafe extern "C" fn G_WriteClientSessionData(client: *mut gclient_t) {
    let s: *const c_char;
    let var: *const c_char;

    s = va(
        c!("%i %i %i %i %i %i %i"),
        (*client).sess.sessionTeam,
        (*client).sess.spectatorTime,
        (*client).sess.spectatorState,
        (*client).sess.spectatorClient,
        (*client).sess.wins,
        (*client).sess.losses,
        (*client).sess.teamLeader,
    );

    var = va(c!("session%i"), client.offset_from(level.clients) as c_int);

    trap_Cvar_Set(var, s);
}

/*
================
G_ReadSessionData

Called on a reconnect
================
*/
#[no_mangle]
pub unsafe extern "C" fn G_ReadSessionData(client: *mut gclient_t) {
    let mut s = [0 as c_char; MAX_STRING_CHARS as usize];
    let var: *const c_char;

    // bk001205 - format
    let mut teamLeader: c_int = 0;
    let mut spectatorState: c_int = 0;
    let mut sessionTeam: c_int = 0;

    var = va(c!("session%i"), client.offset_from(level.clients) as c_int);
    trap_Cvar_VariableStringBuffer(var, s.as_mut_ptr(), s.len() as c_int);

    sscanf(
        s.as_ptr(),
        c!("%i %i %i %i %i %i %i"),
        &mut sessionTeam as *mut c_int,                    // bk010221 - format
        addr_of_mut!((*client).sess.spectatorTime),
        &mut spectatorState as *mut c_int,                 // bk010221 - format
        addr_of_mut!((*client).sess.spectatorClient),
        addr_of_mut!((*client).sess.wins),
        addr_of_mut!((*client).sess.losses),
        &mut teamLeader as *mut c_int,                     // bk010221 - format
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
#[no_mangle]
pub unsafe extern "C" fn G_InitSessionData(client: *mut gclient_t, userinfo: *mut c_char) {
    let sess: *mut clientSession_t;
    let value: *const c_char;

    sess = addr_of_mut!((*client).sess);

    // initial team determination
    if g_gametype.integer >= GT_TEAM {
        if g_teamAutoJoin.integer != 0 {
            (*sess).sessionTeam = PickTeam(-1);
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
            match g_gametype.integer {
                GT_TOURNAMENT => {
                    // if the game is full, go into a waiting mode
                    if level.numNonSpectatorClients >= 2 {
                        (*sess).sessionTeam = TEAM_SPECTATOR;
                    } else {
                        (*sess).sessionTeam = TEAM_FREE;
                    }
                }
                // default, GT_FFA, GT_SINGLE_PLAYER
                _ => {
                    if g_maxGameClients.integer > 0 && level.numNonSpectatorClients >= g_maxGameClients.integer {
                        (*sess).sessionTeam = TEAM_SPECTATOR;
                    } else {
                        (*sess).sessionTeam = TEAM_FREE;
                    }
                }
            }
        }
    }

    (*sess).spectatorState = SPECTATOR_FREE;
    (*sess).spectatorTime = level.time;

    G_WriteClientSessionData(client);
}

/*
==================
G_InitWorldSession

==================
*/
#[no_mangle]
pub unsafe extern "C" fn G_InitWorldSession() {
    let mut s = [0 as c_char; MAX_STRING_CHARS as usize];
    let gt: c_int;

    trap_Cvar_VariableStringBuffer(c!("session"), s.as_mut_ptr(), s.len() as c_int);
    gt = atoi(s.as_ptr());

    // if the gametype changed since the last session, don't use any
    // client sessions
    if g_gametype.integer != gt {
        level.newSession = qtrue;
        G_Printf(c!("Gametype changed, clearing session data.\n"));
    }
}

/*
==================
G_WriteSessionData

==================
*/
#[no_mangle]
pub unsafe extern "C" fn G_WriteSessionData() {
    let mut i: c_int;

    trap_Cvar_Set(c!("session"), va(c!("%i"), g_gametype.integer));

    i = 0;
    while i < level.maxclients {
        if (*level.clients.offset(i as isize)).pers.connected == CON_CONNECTED {
            G_WriteClientSessionData(level.clients.offset(i as isize));
        }
        i += 1;
    }
}
