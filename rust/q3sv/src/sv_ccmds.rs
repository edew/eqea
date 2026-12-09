//! sv_ccmds.c: the operator console commands (map, devmap, map_restart,
//! kick, banUser, status, serverinfo, dumpuser, say, ...), entered from
//! stdin or by rcon.
//!
//! Undefined in the C, stopped at the bound here:
//! - `SV_ConSay_f` `strcat`s the arguments (up to 1023 bytes) after
//!   "console: " in `char text[1024]`; the text is cut at 1023 bytes here.
//!
//! `SV_AddOperatorCommands`' `static qboolean initialized` is
//! [`SV_AddOperatorCommands_initialized`] (public for the tests).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};
use std::ptr::null_mut;

use q3shared::c;
use q3shared::libc::{atoi, strlen};
use q3shared::q_shared::{com_sprintf as Com_sprintf, va_, Q_CleanStr, Q_stricmp, Q_stricmpn, Q_strcat, Q_strncpyz, ShortSwap};
use qcommon::cmd::{Cmd_AddCommand, Cmd_Argc, Cmd_Args, Cmd_Argv};
use qcommon::common::{com_dedicated, com_frameTime, com_sv_running, Com_Printf, Info_Print};
use qcommon::cvar::{Cvar_Get, Cvar_InfoString, Cvar_Set, Cvar_SetLatched, Cvar_SetValue, Cvar_VariableString, Cvar_VariableValue};
use qcommon::files::FS_ReadFile;
use qcommon::net_chan::{NET_AdrToString, NET_OutOfBandPrint, NET_StringToAdr, NA_BAD, NA_BOT, NA_LOOPBACK, NS_SERVER};
use qcommon::vm::{VM_Call, VM_ExplicitArgPtr};

use crate::sv_client::{SV_ClientEnterWorld, SV_DropClient};
use crate::sv_game::{SV_GameClientNum, SV_RestartGameProgs};
use crate::sv_init::{SV_SetConfigstring, SV_Shutdown, SV_SpawnServer};
use crate::sv_main::*;
use crate::sv_world::SV_SectorList_f;
use crate::types::*;

/*
===============================================================================

OPERATOR CONSOLE ONLY COMMANDS

These commands can only be entered from stdin or by a remote operator datagram
===============================================================================
*/

/// Returns the player with name from Cmd_Argv(1)
pub unsafe fn SV_GetPlayerByName() -> *mut client_t {
    let mut cleanName = [0 as c_char; 64];

    // make sure server is running
    if (*com_sv_running).integer == 0 {
        return null_mut();
    }

    if Cmd_Argc() < 2 {
        Com_Printf(c!("No player specified.\n"));
        return null_mut();
    }

    let s = Cmd_Argv(1);

    // check for a name match
    let mut cl = svs.clients;
    for _i in 0..(*sv_maxclients).integer {
        let c = cl;
        cl = cl.add(1);
        if (*c).state == 0 {
            continue;
        }
        if Q_stricmp((*c).name.as_ptr(), s) == 0 {
            return c;
        }

        Q_strncpyz(cleanName.as_mut_ptr(), (*c).name.as_ptr(), cleanName.len() as c_int);
        Q_CleanStr(cleanName.as_mut_ptr());
        if Q_stricmp(cleanName.as_ptr(), s) == 0 {
            return c;
        }
    }

    Com_Printf(c!("Player %s is not on the server\n"), s);

    null_mut()
}

/// Returns the player with idnum from Cmd_Argv(1)
pub unsafe fn SV_GetPlayerByNum() -> *mut client_t {
    // make sure server is running
    if (*com_sv_running).integer == 0 {
        return null_mut();
    }

    if Cmd_Argc() < 2 {
        Com_Printf(c!("No player specified.\n"));
        return null_mut();
    }

    let s = Cmd_Argv(1);

    let mut i = 0;
    while *s.add(i) != 0 {
        if *s.add(i) < b'0' as c_char || *s.add(i) > b'9' as c_char {
            Com_Printf(c!("Bad slot number: %s\n"), s);
            return null_mut();
        }
        i += 1;
    }
    let idnum = atoi(s);
    if idnum < 0 || idnum >= (*sv_maxclients).integer {
        Com_Printf(c!("Bad client slot: %i\n"), idnum);
        return null_mut();
    }

    let cl = svs.clients.offset(idnum as isize);
    if (*cl).state == 0 {
        Com_Printf(c!("Client %i is not active\n"), idnum);
        return null_mut();
    }
    cl
}

//=========================================================

/// Restart the server on a different map
pub unsafe extern "C" fn SV_Map_f() {
    let mut expanded = [0 as c_char; MAX_QPATH as usize];
    let mut mapname = [0 as c_char; MAX_QPATH as usize];
    let cheat: bool;
    let killBots: c_int;

    let map = Cmd_Argv(1);
    if map.is_null() {
        return;
    }

    // make sure the level exists before trying to change, so that
    // a typo at the server console won't end the game
    Com_sprintf(expanded.as_mut_ptr(), expanded.len() as c_int, c!("maps/%s.bsp"), map);
    if FS_ReadFile(expanded.as_ptr(), null_mut()) == -1 {
        Com_Printf(c!("Can't find map %s\n"), expanded.as_ptr());
        return;
    }

    // force latched values to get set
    Cvar_Get(c!("g_gametype"), c!("0"), CVAR_SERVERINFO | CVAR_USERINFO | CVAR_LATCH);

    let cmd = Cmd_Argv(0);
    if Q_stricmpn(cmd, c!("sp"), 2) == 0 {
        Cvar_SetValue(c!("g_gametype"), GT_SINGLE_PLAYER as f32);
        Cvar_SetValue(c!("g_doWarmup"), 0.0);
        // may not set sv_maxclients directly, always set latched
        Cvar_SetLatched(c!("sv_maxclients"), c!("8"));
        // cmd += 2;
        cheat = false;
        killBots = 1;
    } else {
        if Q_stricmp(cmd, c!("devmap")) == 0 || Q_stricmp(cmd, c!("spdevmap")) == 0 {
            cheat = true;
            killBots = 1;
        } else {
            cheat = false;
            killBots = 0;
        }
        if (*sv_gametype).integer == GT_SINGLE_PLAYER as c_int {
            Cvar_SetValue(c!("g_gametype"), GT_FFA as f32);
        }
    }

    // save the map name here cause on a map restart we reload the q3config.cfg
    // and thus nuke the arguments of the map command
    Q_strncpyz(mapname.as_mut_ptr(), map, mapname.len() as c_int);

    // start up the map
    SV_SpawnServer(mapname.as_mut_ptr(), killBots);

    // set the cheat value
    // if the level was started with "map <levelname>", then
    // cheats will not be allowed.  If started with "devmap <levelname>"
    // then cheats will be allowed
    if cheat {
        Cvar_Set(c!("sv_cheats"), c!("1"));
    } else {
        Cvar_Set(c!("sv_cheats"), c!("0"));
    }
}

/// Completely restarts a level, but doesn't send a new gamestate to the clients.
/// This allows fair starts with variable load times.
pub unsafe extern "C" fn SV_MapRestart_f() {
    // make sure we aren't restarting twice in the same frame
    if com_frameTime == sv.serverId {
        return;
    }

    // make sure server is running
    if (*com_sv_running).integer == 0 {
        Com_Printf(c!("Server is not running.\n"));
        return;
    }

    if sv.restartTime != 0 {
        return;
    }

    let delay = if Cmd_Argc() > 1 { atoi(Cmd_Argv(1)) } else { 5 };
    if delay != 0 && Cvar_VariableValue(c!("g_doWarmup")) == 0.0 {
        sv.restartTime = svs.time.wrapping_add(delay.wrapping_mul(1000));
        SV_SetConfigstring(CS_WARMUP, va_(c!("%i"), sv.restartTime));
        return;
    }

    // check for changes in variables that can't just be restarted
    // check for maxclients change
    if (*sv_maxclients).modified != 0 || (*sv_gametype).modified != 0 {
        let mut mapname = [0 as c_char; MAX_QPATH as usize];

        Com_Printf(c!("variable change -- restarting.\n"));
        // restart the map the slow way
        Q_strncpyz(mapname.as_mut_ptr(), Cvar_VariableString(c!("mapname")), mapname.len() as c_int);

        SV_SpawnServer(mapname.as_mut_ptr(), 0);
        return;
    }

    // toggle the server bit so clients can detect that a
    // map_restart has happened
    svs.snapFlagServerBit ^= SNAPFLAG_SERVERCOUNT;

    // generate a new serverid
    // TTimo - don't update restartedserverId there, otherwise we won't deal correctly with multiple map_restart
    sv.serverId = com_frameTime;
    Cvar_Set(c!("sv_serverid"), va_(c!("%i"), sv.serverId));

    // reset all the vm data in place without changing memory allocation
    // note that we do NOT set sv.state = SS_LOADING, so configstrings that
    // had been changed from their default values will generate broadcast updates
    sv.state = SS_LOADING;
    sv.restarting = 1;

    SV_RestartGameProgs();

    // run a few frames to allow everything to settle
    for _i in 0..3 {
        VM_Call(gvm, GAME_RUN_FRAME as c_int, svs.time);
        svs.time = svs.time.wrapping_add(100);
    }

    sv.state = SS_GAME;
    sv.restarting = 0;

    // connect and begin all the clients
    for i in 0..(*sv_maxclients).integer {
        let client = svs.clients.offset(i as isize);

        // send the new gamestate to all connected clients
        if (*client).state < CS_CONNECTED {
            continue;
        }

        let isBot: c_int = ((*client).netchan.remoteAddress.type_ == NA_BOT) as c_int;

        // add the map_restart command
        SV_AddServerCommand(client, c!("map_restart\n"));

        // connect the client again, without the firstTime flag
        let denied = VM_ExplicitArgPtr(gvm, VM_Call(gvm, GAME_CLIENT_CONNECT as c_int, i, 0 as c_int, isBot)) as *mut c_char;
        if !denied.is_null() {
            // this generally shouldn't happen, because the client
            // was connected before the level change
            SV_DropClient(client, denied);
            Com_Printf(c!("SV_MapRestart_f(%d): dropped client %i - denied!\n"), delay, i); // bk010125
            continue;
        }

        (*client).state = CS_ACTIVE;

        SV_ClientEnterWorld(client, &mut (*client).lastUsercmd);
    }

    // run another frame to allow things to look at all the players
    VM_Call(gvm, GAME_RUN_FRAME as c_int, svs.time);
    svs.time = svs.time.wrapping_add(100);
}

//===============================================================

/// Kick a user off of the server  FIXME: move to game
pub unsafe extern "C" fn SV_Kick_f() {
    // make sure server is running
    if (*com_sv_running).integer == 0 {
        Com_Printf(c!("Server is not running.\n"));
        return;
    }

    if Cmd_Argc() != 2 {
        Com_Printf(c!("Usage: kick <player name>\nkick all = kick everyone\nkick allbots = kick all bots\n"));
        return;
    }

    let cl = SV_GetPlayerByName();
    if cl.is_null() {
        if Q_stricmp(Cmd_Argv(1), c!("all")) == 0 {
            let mut c = svs.clients;
            for _i in 0..(*sv_maxclients).integer {
                let cl = c;
                c = c.add(1);
                if (*cl).state == 0 {
                    continue;
                }
                if (*cl).netchan.remoteAddress.type_ == NA_LOOPBACK {
                    continue;
                }
                SV_DropClient(cl, c!("was kicked"));
                (*cl).lastPacketTime = svs.time; // in case there is a funny zombie
            }
        } else if Q_stricmp(Cmd_Argv(1), c!("allbots")) == 0 {
            let mut c = svs.clients;
            for _i in 0..(*sv_maxclients).integer {
                let cl = c;
                c = c.add(1);
                if (*cl).state == 0 {
                    continue;
                }
                if (*cl).netchan.remoteAddress.type_ != NA_BOT {
                    continue;
                }
                SV_DropClient(cl, c!("was kicked"));
                (*cl).lastPacketTime = svs.time; // in case there is a funny zombie
            }
        }
        return;
    }
    if (*cl).netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(null_mut(), c!("print \"%s\""), c!("Cannot kick host player\n"));
        return;
    }

    SV_DropClient(cl, c!("was kicked"));
    (*cl).lastPacketTime = svs.time; // in case there is a funny zombie
}

/// Resolve the authorize server once and send it "banUser <ip>" for cl:
/// the shared tail of SV_Ban_f and SV_BanNum_f.
unsafe fn ban_through_authorize_server(cl: *mut client_t) {
    // look up the authorize server's IP
    if svs.authorizeAddress.ip[0] == 0 && svs.authorizeAddress.type_ != NA_BAD {
        Com_Printf(c!("Resolving %s\n"), AUTHORIZE_SERVER_NAME.as_ptr());
        if NET_StringToAdr(AUTHORIZE_SERVER_NAME.as_ptr() as *const c_char, &mut svs.authorizeAddress) == 0 {
            Com_Printf(c!("Couldn't resolve address\n"));
            return;
        }
        svs.authorizeAddress.port = ShortSwap(PORT_AUTHORIZE as i16) as u16;
        Com_Printf(
            c!("%s resolved to %i.%i.%i.%i:%i\n"),
            AUTHORIZE_SERVER_NAME.as_ptr(),
            svs.authorizeAddress.ip[0] as c_int,
            svs.authorizeAddress.ip[1] as c_int,
            svs.authorizeAddress.ip[2] as c_int,
            svs.authorizeAddress.ip[3] as c_int,
            ShortSwap(svs.authorizeAddress.port as i16) as c_int,
        );
    }

    // otherwise send their ip to the authorize server
    if svs.authorizeAddress.type_ != NA_BAD {
        let ip = (*cl).netchan.remoteAddress.ip;
        NET_OutOfBandPrint(
            NS_SERVER,
            svs.authorizeAddress,
            c!("banUser %i.%i.%i.%i"),
            ip[0] as c_int,
            ip[1] as c_int,
            ip[2] as c_int,
            ip[3] as c_int,
        );
        Com_Printf(c!("%s was banned from coming back\n"), (*cl).name.as_ptr());
    }
}

/// Ban a user from being able to play on this server through the auth
/// server
pub unsafe extern "C" fn SV_Ban_f() {
    // make sure server is running
    if (*com_sv_running).integer == 0 {
        Com_Printf(c!("Server is not running.\n"));
        return;
    }

    if Cmd_Argc() != 2 {
        Com_Printf(c!("Usage: banUser <player name>\n"));
        return;
    }

    let cl = SV_GetPlayerByName();

    if cl.is_null() {
        return;
    }

    if (*cl).netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(null_mut(), c!("print \"%s\""), c!("Cannot kick host player\n"));
        return;
    }

    ban_through_authorize_server(cl);
}

/// Ban a user from being able to play on this server through the auth
/// server
pub unsafe extern "C" fn SV_BanNum_f() {
    // make sure server is running
    if (*com_sv_running).integer == 0 {
        Com_Printf(c!("Server is not running.\n"));
        return;
    }

    if Cmd_Argc() != 2 {
        Com_Printf(c!("Usage: banClient <client number>\n"));
        return;
    }

    let cl = SV_GetPlayerByNum();
    if cl.is_null() {
        return;
    }
    if (*cl).netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(null_mut(), c!("print \"%s\""), c!("Cannot kick host player\n"));
        return;
    }

    ban_through_authorize_server(cl);
}

/// Kick a user off of the server  FIXME: move to game
pub unsafe extern "C" fn SV_KickNum_f() {
    // make sure server is running
    if (*com_sv_running).integer == 0 {
        Com_Printf(c!("Server is not running.\n"));
        return;
    }

    if Cmd_Argc() != 2 {
        Com_Printf(c!("Usage: kicknum <client number>\n"));
        return;
    }

    let cl = SV_GetPlayerByNum();
    if cl.is_null() {
        return;
    }
    if (*cl).netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(null_mut(), c!("print \"%s\""), c!("Cannot kick host player\n"));
        return;
    }

    SV_DropClient(cl, c!("was kicked"));
    (*cl).lastPacketTime = svs.time; // in case there is a funny zombie
}

pub unsafe extern "C" fn SV_Status_f() {
    // make sure server is running
    if (*com_sv_running).integer == 0 {
        Com_Printf(c!("Server is not running.\n"));
        return;
    }

    Com_Printf(c!("map: %s\n"), (*sv_mapname).string);

    Com_Printf(c!("num score ping name            lastmsg address               qport rate\n"));
    Com_Printf(c!("--- ----- ---- --------------- ------- --------------------- ----- -----\n"));
    let mut c = svs.clients;
    for i in 0..(*sv_maxclients).integer {
        let cl = &*c;
        c = c.add(1);
        if cl.state == 0 {
            continue;
        }
        Com_Printf(c!("%3i "), i);
        let ps = SV_GameClientNum(i);
        Com_Printf(c!("%5i "), (*ps).persistant[PERS_SCORE as usize]);

        if cl.state == CS_CONNECTED {
            Com_Printf(c!("CNCT "));
        } else if cl.state == CS_ZOMBIE {
            Com_Printf(c!("ZMBI "));
        } else {
            let ping = if cl.ping < 9999 { cl.ping } else { 9999 };
            Com_Printf(c!("%4i "), ping);
        }

        Com_Printf(c!("%s"), cl.name.as_ptr());
        // TTimo adding a ^7 to reset the color
        // NOTE: colored names in status breaks the padding (WONTFIX)
        Com_Printf(c!("^7"));
        let l = (16usize).wrapping_sub(strlen(cl.name.as_ptr())) as c_int;
        for _j in 0..l {
            Com_Printf(c!(" "));
        }

        Com_Printf(c!("%7i "), svs.time.wrapping_sub(cl.lastPacketTime));

        let s = NET_AdrToString(cl.netchan.remoteAddress);
        Com_Printf(c!("%s"), s);
        let l = (22usize).wrapping_sub(strlen(s)) as c_int;
        for _j in 0..l {
            Com_Printf(c!(" "));
        }

        Com_Printf(c!("%5i"), cl.netchan.qport);

        Com_Printf(c!(" %5i"), cl.rate);

        Com_Printf(c!("\n"));
    }
    Com_Printf(c!("\n"));
}

pub unsafe extern "C" fn SV_ConSay_f() {
    let mut text = [0 as c_char; 1024];

    // make sure server is running
    if (*com_sv_running).integer == 0 {
        Com_Printf(c!("Server is not running.\n"));
        return;
    }

    if Cmd_Argc() < 2 {
        return;
    }

    Q_strncpyz(text.as_mut_ptr(), c!("console: "), text.len() as c_int);
    let mut p = Cmd_Args();

    if *p == b'"' as c_char {
        p = p.add(1);
        *p.add(strlen(p)).sub(1) = 0;
    }

    Q_strcat(text.as_mut_ptr(), text.len() as c_int, p);

    SV_SendServerCommand!(null_mut(), c!("chat \"%s\n\""), text.as_ptr());
}

/// Also called by SV_DropClient, SV_DirectConnect, and SV_SpawnServer
#[no_mangle]
pub unsafe extern "C" fn SV_Heartbeat_f() {
    svs.nextHeartbeatTime = -9999999;
}

/// Examine the serverinfo string
pub unsafe extern "C" fn SV_Serverinfo_f() {
    Com_Printf(c!("Server info settings:\n"));
    Info_Print(Cvar_InfoString(CVAR_SERVERINFO));
}

/// Examine or change the serverinfo string
pub unsafe extern "C" fn SV_Systeminfo_f() {
    Com_Printf(c!("System info settings:\n"));
    Info_Print(Cvar_InfoString(CVAR_SYSTEMINFO));
}

/// Examine all a users info strings FIXME: move to game
pub unsafe extern "C" fn SV_DumpUser_f() {
    // make sure server is running
    if (*com_sv_running).integer == 0 {
        Com_Printf(c!("Server is not running.\n"));
        return;
    }

    if Cmd_Argc() != 2 {
        Com_Printf(c!("Usage: info <userid>\n"));
        return;
    }

    let cl = SV_GetPlayerByName();
    if cl.is_null() {
        return;
    }

    Com_Printf(c!("userinfo\n"));
    Com_Printf(c!("--------\n"));
    Info_Print((*cl).userinfo.as_ptr());
}

pub unsafe extern "C" fn SV_KillServer_f() {
    SV_Shutdown(c!("killserver") as *mut c_char);
}

//===========================================================

/// SV_AddOperatorCommands' `static qboolean initialized`.
pub static mut SV_AddOperatorCommands_initialized: c_int = 0;

#[no_mangle]
pub unsafe extern "C" fn SV_AddOperatorCommands() {
    if SV_AddOperatorCommands_initialized != 0 {
        return;
    }
    SV_AddOperatorCommands_initialized = 1;

    Cmd_AddCommand(c!("heartbeat"), Some(SV_Heartbeat_f));
    Cmd_AddCommand(c!("kick"), Some(SV_Kick_f));
    Cmd_AddCommand(c!("banUser"), Some(SV_Ban_f));
    Cmd_AddCommand(c!("banClient"), Some(SV_BanNum_f));
    Cmd_AddCommand(c!("clientkick"), Some(SV_KickNum_f));
    Cmd_AddCommand(c!("status"), Some(SV_Status_f));
    Cmd_AddCommand(c!("serverinfo"), Some(SV_Serverinfo_f));
    Cmd_AddCommand(c!("systeminfo"), Some(SV_Systeminfo_f));
    Cmd_AddCommand(c!("dumpuser"), Some(SV_DumpUser_f));
    Cmd_AddCommand(c!("map_restart"), Some(SV_MapRestart_f));
    Cmd_AddCommand(c!("sectorlist"), Some(SV_SectorList_f));
    Cmd_AddCommand(c!("map"), Some(SV_Map_f));
    // #ifndef PRE_RELEASE_DEMO: the build never defines it
    Cmd_AddCommand(c!("devmap"), Some(SV_Map_f));
    Cmd_AddCommand(c!("spmap"), Some(SV_Map_f));
    Cmd_AddCommand(c!("spdevmap"), Some(SV_Map_f));
    Cmd_AddCommand(c!("killserver"), Some(SV_KillServer_f));
    if (*com_dedicated).integer != 0 {
        Cmd_AddCommand(c!("say"), Some(SV_ConSay_f));
    }
}

#[no_mangle]
pub unsafe extern "C" fn SV_RemoveOperatorCommands() {
    // #if 0 in the C: removing these won't let the server start again
}
