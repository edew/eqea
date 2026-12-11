//! sv_ccmds.c: the operator console commands (map, devmap, map_restart,
//! kick, banUser, status, serverinfo, dumpuser, say, ...), entered from
//! stdin or by rcon.
//!
//! Undefined in the C, stopped at the bound here:
//! - `SV_ConSay_f` `strcat`s the arguments (up to 1023 bytes) after
//!   "console: " in `char text[1024]`; the text is cut at 1023 bytes here.
//!
//! `SV_AddOperatorCommands`' `static qboolean initialized` is
//! `ServerState::operator_commands`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::error::ComResult;
use std::ffi::{c_char, c_int};
use std::ptr::null_mut;
use std::sync::atomic::Ordering::Relaxed;

use q3shared::c;
use q3shared::libc::{atoi, strlen};
use q3shared::q_shared::{Q_CleanStr, Q_strcat, Q_stricmp, Q_stricmpn, Q_strncpyz, ShortSwap};
use qcommon::cmd::{cmd_add_command, Cmd_Argc, Cmd_Args, Cmd_Argv};
use qcommon::common::{com_dedicated, com_frameTime, com_sv_running, Info_Print};
use qcommon::cvar::{
    Cvar_Get, Cvar_InfoString, Cvar_Set, Cvar_SetLatched, Cvar_SetValue, Cvar_VariableString, Cvar_VariableValue,
};
use qcommon::files::FS_ReadFile;
use qcommon::net_chan::{NET_AdrToString, NET_StringToAdr, NA_BAD, NA_BOT, NA_LOOPBACK, NS_SERVER};
use qcommon::vm::vm_call;

use crate::state::{state, ServerState, SvState};
use crate::sv_client::{SV_ClientEnterWorld, SV_DropClient};
use crate::sv_game::{SV_GameClientNum, SV_RestartGameProgs};
use crate::sv_init::{SV_SetConfigstring, SV_Shutdown, SV_SpawnServer};
use crate::sv_main::*;
use crate::sv_world::SV_SectorList_f;
use q3types::*;

/*
===============================================================================

OPERATOR CONSOLE ONLY COMMANDS

These commands can only be entered from stdin or by a remote operator datagram
===============================================================================
*/

/// Returns the player with name from Cmd_Argv(1)
pub(crate) unsafe fn SV_GetPlayerByName(st: &ServerState) -> Option<usize> {
    let mut cleanName = [0 as c_char; 64];

    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        return None;
    }

    if Cmd_Argc() < 2 {
        com_printf!(c!("No player specified.\n"));
        return None;
    }

    let s = Cmd_Argv(1);

    // check for a name match
    for (i, c) in st.svs.clients.iter().enumerate().take(maxclients()) {
        if c.state == 0 {
            continue;
        }
        if Q_stricmp(c.name.as_ptr(), s) == 0 {
            return Some(i);
        }

        Q_strncpyz(cleanName.as_mut_ptr(), c.name.as_ptr(), cleanName.len() as c_int);
        Q_CleanStr(cleanName.as_mut_ptr());
        if Q_stricmp(cleanName.as_ptr(), s) == 0 {
            return Some(i);
        }
    }

    com_printf!(c!("Player %s is not on the server\n"), s);

    None
}

/// Returns the player with idnum from Cmd_Argv(1)
pub(crate) unsafe fn SV_GetPlayerByNum(st: &ServerState) -> Option<usize> {
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        return None;
    }

    if Cmd_Argc() < 2 {
        com_printf!(c!("No player specified.\n"));
        return None;
    }

    let s = Cmd_Argv(1);

    let mut i = 0;
    while *s.add(i) != 0 {
        if *s.add(i) < b'0' as c_char || *s.add(i) > b'9' as c_char {
            com_printf!(c!("Bad slot number: %s\n"), s);
            return None;
        }
        i += 1;
    }
    let idnum = atoi(s);
    if idnum < 0 || idnum >= sv_maxclients.get().integer() {
        com_printf!(c!("Bad client slot: %i\n"), idnum);
        return None;
    }

    if st.svs.clients[idnum as usize].state == 0 {
        com_printf!(c!("Client %i is not active\n"), idnum);
        return None;
    }
    Some(idnum as usize)
}

//=========================================================

/// Restart the server on a different map
pub unsafe fn SV_Map_f() -> ComResult<()> {
    let mut expanded = [0 as c_char; MAX_QPATH as usize];
    let mut mapname = [0 as c_char; MAX_QPATH as usize];
    let cheat: bool;
    let killBots: c_int;

    let map = Cmd_Argv(1);
    if map.is_null() {
        return Ok(());
    }

    // make sure the level exists before trying to change, so that
    // a typo at the server console won't end the game
    com_sprintf!(expanded.as_mut_ptr(), expanded.len() as c_int, c!("maps/%s.bsp"), map);
    if FS_ReadFile(expanded.as_ptr(), null_mut())? == -1 {
        com_printf!(c!("Can't find map %s\n"), expanded.as_ptr());
        return Ok(());
    }

    // force latched values to get set
    Cvar_Get(c!("g_gametype"), c!("0"), CVAR_SERVERINFO | CVAR_USERINFO | CVAR_LATCH)?;

    let cmd = Cmd_Argv(0);
    if Q_stricmpn(cmd, c!("sp"), 2) == 0 {
        Cvar_SetValue(c!("g_gametype"), GT_SINGLE_PLAYER as f32)?;
        Cvar_SetValue(c!("g_doWarmup"), 0.0)?;
        // may not set sv_maxclients directly, always set latched
        Cvar_SetLatched(c!("sv_maxclients"), c!("8"))?;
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
        if sv_gametype.get().integer() == GT_SINGLE_PLAYER as c_int {
            Cvar_SetValue(c!("g_gametype"), GT_FFA as f32)?;
        }
    }

    // save the map name here cause on a map restart we reload the q3config.cfg
    // and thus nuke the arguments of the map command
    Q_strncpyz(mapname.as_mut_ptr(), map, mapname.len() as c_int);

    // start up the map
    SV_SpawnServer(mapname.as_mut_ptr(), killBots)?;

    // set the cheat value
    // if the level was started with "map <levelname>", then
    // cheats will not be allowed.  If started with "devmap <levelname>"
    // then cheats will be allowed
    if cheat {
        Cvar_Set(c!("sv_cheats"), c!("1"))?;
    } else {
        Cvar_Set(c!("sv_cheats"), c!("0"))?;
    }
    Ok(())
}

/// Completely restarts a level, but doesn't send a new gamestate to the clients.
/// This allows fair starts with variable load times.
pub unsafe fn SV_MapRestart_f() -> ComResult<()> {
    let st = state();
    // make sure we aren't restarting twice in the same frame
    if com_frameTime.load(Relaxed) == st.sv.serverId {
        return Ok(());
    }

    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c!("Server is not running.\n"));
        return Ok(());
    }

    if st.sv.restartTime != 0 {
        return Ok(());
    }

    let delay = if Cmd_Argc() > 1 { atoi(Cmd_Argv(1)) } else { 5 };
    if delay != 0 && Cvar_VariableValue(c!("g_doWarmup")) == 0.0 {
        st.sv.restartTime = st.svs.time.wrapping_add(delay.wrapping_mul(1000));
        SV_SetConfigstring(CS_WARMUP, va!(c!("%i"), st.sv.restartTime))?;
        return Ok(());
    }

    // check for changes in variables that can't just be restarted
    // check for maxclients change
    if sv_maxclients.get().modified() || sv_gametype.get().modified() {
        let mut mapname = [0 as c_char; MAX_QPATH as usize];

        com_printf!(c!("variable change -- restarting.\n"));
        // restart the map the slow way
        Q_strncpyz(mapname.as_mut_ptr(), Cvar_VariableString(c!("mapname")), mapname.len() as c_int);

        SV_SpawnServer(mapname.as_mut_ptr(), 0)?;
        return Ok(());
    }

    // toggle the server bit so clients can detect that a
    // map_restart has happened
    st.svs.snapFlagServerBit ^= SNAPFLAG_SERVERCOUNT;

    // generate a new serverid
    // TTimo - don't update restartedserverId there, otherwise we won't deal correctly with multiple map_restart
    st.sv.serverId = com_frameTime.load(Relaxed);
    Cvar_Set(c!("sv_serverid"), va!(c!("%i"), st.sv.serverId))?;

    // reset all the vm data in place without changing memory allocation
    // note that we do NOT set sv.state = SS_LOADING, so configstrings that
    // had been changed from their default values will generate broadcast updates
    st.sv.state = SvState::Loading;
    st.sv.restarting = true;

    SV_RestartGameProgs()?;

    // run a few frames to allow everything to settle
    for _i in 0..3 {
        let st = state();
        vm_call(st.gvm, GAME_RUN_FRAME as c_int, &[st.svs.time])?;
        let st = state();
        st.svs.time = st.svs.time.wrapping_add(100);
    }

    let st = state();
    st.sv.state = SvState::Game;
    st.sv.restarting = false;

    // connect and begin all the clients
    for i in 0..maxclients() {
        let client = &state().svs.clients[i];

        // send the new gamestate to all connected clients
        if client.state < CS_CONNECTED {
            continue;
        }

        let isBot: c_int = (client.netchan.remoteAddress.type_ == NA_BOT) as c_int;

        // add the map_restart command
        SV_AddServerCommand(i, c!("map_restart\n"))?;

        // connect the client again, without the firstTime flag
        let gvm = state().gvm;
        let denied = {
            let r = vm_call(gvm, GAME_CLIENT_CONNECT as c_int, &[i as c_int, 0 as c_int, isBot])?;
            (*gvm).explicit_arg_string(r)?
        };
        if !denied.is_null() {
            // this generally shouldn't happen, because the client
            // was connected before the level change
            SV_DropClient(i, denied)?;
            com_printf!(c!("SV_MapRestart_f(%d): dropped client %i - denied!\n"), delay, i as c_int); // bk010125
            continue;
        }

        let client = &mut state().svs.clients[i];
        client.state = CS_ACTIVE;

        let cmd = client.lastUsercmd;
        SV_ClientEnterWorld(i, &cmd)?;
    }

    // run another frame to allow things to look at all the players
    let st = state();
    vm_call(st.gvm, GAME_RUN_FRAME as c_int, &[st.svs.time])?;
    let st = state();
    st.svs.time = st.svs.time.wrapping_add(100);
    Ok(())
}

//===============================================================

/// Kick a user off of the server  FIXME: move to game
pub unsafe fn SV_Kick_f() -> ComResult<()> {
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c!("Server is not running.\n"));
        return Ok(());
    }

    if Cmd_Argc() != 2 {
        com_printf!(c!("Usage: kick <player name>\nkick all = kick everyone\nkick allbots = kick all bots\n"));
        return Ok(());
    }

    let Some(cl) = SV_GetPlayerByName(state()) else {
        if Q_stricmp(Cmd_Argv(1), c!("all")) == 0 {
            for i in 0..maxclients() {
                let cl = &state().svs.clients[i];
                if cl.state == 0 {
                    continue;
                }
                if cl.netchan.remoteAddress.type_ == NA_LOOPBACK {
                    continue;
                }
                SV_DropClient(i, c!("was kicked"))?;
                kicked(i); // in case there is a funny zombie
            }
        } else if Q_stricmp(Cmd_Argv(1), c!("allbots")) == 0 {
            for i in 0..maxclients() {
                let cl = &state().svs.clients[i];
                if cl.state == 0 {
                    continue;
                }
                if cl.netchan.remoteAddress.type_ != NA_BOT {
                    continue;
                }
                SV_DropClient(i, c!("was kicked"))?;
                kicked(i); // in case there is a funny zombie
            }
        }
        return Ok(());
    };
    if state().svs.clients[cl].netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(None, c!("print \"%s\""), c!("Cannot kick host player\n"))?;
        return Ok(());
    }

    SV_DropClient(cl, c!("was kicked"))?;
    kicked(cl); // in case there is a funny zombie;
    Ok(())
}

/// `cl->lastPacketTime = svs.time` after a kick.
unsafe fn kicked(cl: usize) {
    let st = state();
    st.svs.clients[cl].lastPacketTime = st.svs.time;
}

/// Resolve the authorize server once and send it "banUser <ip>" for cl:
/// the shared tail of SV_Ban_f and SV_BanNum_f.
unsafe fn ban_through_authorize_server(st: &mut ServerState, cl: usize) {
    let svs = &mut st.svs;
    // look up the authorize server's IP
    if svs.authorizeAddress.ip[0] == 0 && svs.authorizeAddress.type_ != NA_BAD {
        com_printf!(c!("Resolving %s\n"), AUTHORIZE_SERVER_NAME.as_ptr());
        if NET_StringToAdr(AUTHORIZE_SERVER_NAME.as_ptr() as *const c_char, &mut svs.authorizeAddress) == 0 {
            com_printf!(c!("Couldn't resolve address\n"));
            return;
        }
        svs.authorizeAddress.port = ShortSwap(PORT_AUTHORIZE as i16) as u16;
        com_printf!(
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
        let cl = &svs.clients[cl];
        let ip = cl.netchan.remoteAddress.ip;
        net_out_of_band_print!(
            NS_SERVER,
            svs.authorizeAddress,
            c!("banUser %i.%i.%i.%i"),
            ip[0] as c_int,
            ip[1] as c_int,
            ip[2] as c_int,
            ip[3] as c_int,
        );
        com_printf!(c!("%s was banned from coming back\n"), cl.name.as_ptr());
    }
}

/// Ban a user from being able to play on this server through the auth
/// server
pub unsafe fn SV_Ban_f() -> ComResult<()> {
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c!("Server is not running.\n"));
        return Ok(());
    }

    if Cmd_Argc() != 2 {
        com_printf!(c!("Usage: banUser <player name>\n"));
        return Ok(());
    }

    let Some(cl) = SV_GetPlayerByName(state()) else {
        return Ok(());
    };

    if state().svs.clients[cl].netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(None, c!("print \"%s\""), c!("Cannot kick host player\n"))?;
        return Ok(());
    }

    ban_through_authorize_server(state(), cl);
    Ok(())
}

/// Ban a user from being able to play on this server through the auth
/// server
pub unsafe fn SV_BanNum_f() -> ComResult<()> {
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c!("Server is not running.\n"));
        return Ok(());
    }

    if Cmd_Argc() != 2 {
        com_printf!(c!("Usage: banClient <client number>\n"));
        return Ok(());
    }

    let Some(cl) = SV_GetPlayerByNum(state()) else {
        return Ok(());
    };
    if state().svs.clients[cl].netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(None, c!("print \"%s\""), c!("Cannot kick host player\n"))?;
        return Ok(());
    }

    ban_through_authorize_server(state(), cl);
    Ok(())
}

/// Kick a user off of the server  FIXME: move to game
pub unsafe fn SV_KickNum_f() -> ComResult<()> {
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c!("Server is not running.\n"));
        return Ok(());
    }

    if Cmd_Argc() != 2 {
        com_printf!(c!("Usage: kicknum <client number>\n"));
        return Ok(());
    }

    let Some(cl) = SV_GetPlayerByNum(state()) else {
        return Ok(());
    };
    if state().svs.clients[cl].netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(None, c!("print \"%s\""), c!("Cannot kick host player\n"))?;
        return Ok(());
    }

    SV_DropClient(cl, c!("was kicked"))?;
    kicked(cl); // in case there is a funny zombie;
    Ok(())
}

pub unsafe fn SV_Status_f() -> ComResult<()> {
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c!("Server is not running.\n"));
        return Ok(());
    }

    com_printf!(c!("map: %s\n"), sv_mapname.get().string_ptr());

    com_printf!(c!("num score ping name            lastmsg address               qport rate\n"));
    com_printf!(c!("--- ----- ---- --------------- ------- --------------------- ----- -----\n"));
    let st = state();
    for (i, cl) in st.svs.clients.iter().enumerate().take(maxclients()) {
        let i = i as c_int;
        if cl.state == 0 {
            continue;
        }
        com_printf!(c!("%3i "), i);
        let ps = SV_GameClientNum(&st.sv, i);
        com_printf!(c!("%5i "), (*ps).persistant[PERS_SCORE as usize]);

        if cl.state == CS_CONNECTED {
            com_printf!(c!("CNCT "));
        } else if cl.state == CS_ZOMBIE {
            com_printf!(c!("ZMBI "));
        } else {
            let ping = if cl.ping < 9999 { cl.ping } else { 9999 };
            com_printf!(c!("%4i "), ping);
        }

        com_printf!(c!("%s"), cl.name.as_ptr());
        // TTimo adding a ^7 to reset the color
        // NOTE: colored names in status breaks the padding (WONTFIX)
        com_printf!(c!("^7"));
        let l = (16usize).wrapping_sub(strlen(cl.name.as_ptr())) as c_int;
        for _j in 0..l {
            com_printf!(c!(" "));
        }

        com_printf!(c!("%7i "), st.svs.time.wrapping_sub(cl.lastPacketTime));

        let s = NET_AdrToString(cl.netchan.remoteAddress);
        com_printf!(c!("%s"), s);
        let l = (22usize).wrapping_sub(strlen(s)) as c_int;
        for _j in 0..l {
            com_printf!(c!(" "));
        }

        com_printf!(c!("%5i"), cl.netchan.qport);

        com_printf!(c!(" %5i"), cl.rate);

        com_printf!(c!("\n"));
    }
    com_printf!(c!("\n"));
    Ok(())
}

pub unsafe fn SV_ConSay_f() -> ComResult<()> {
    let mut text = [0 as c_char; 1024];

    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c!("Server is not running.\n"));
        return Ok(());
    }

    if Cmd_Argc() < 2 {
        return Ok(());
    }

    Q_strncpyz(text.as_mut_ptr(), c!("console: "), text.len() as c_int);
    let mut p = Cmd_Args();

    if *p == b'"' as c_char {
        p = p.add(1);
        *p.add(strlen(p)).sub(1) = 0;
    }

    Q_strcat(text.as_mut_ptr(), text.len() as c_int, p);

    SV_SendServerCommand!(None, c!("chat \"%s\n\""), text.as_ptr())?;
    Ok(())
}

/// Also called by SV_DropClient, SV_DirectConnect, and SV_SpawnServer
pub unsafe fn SV_Heartbeat_f() -> ComResult<()> {
    state().svs.nextHeartbeatTime = -9999999;
    Ok(())
}

/// Examine the serverinfo string
pub unsafe fn SV_Serverinfo_f() -> ComResult<()> {
    com_printf!(c!("Server info settings:\n"));
    Info_Print(Cvar_InfoString(CVAR_SERVERINFO));
    Ok(())
}

/// Examine or change the serverinfo string
pub unsafe fn SV_Systeminfo_f() -> ComResult<()> {
    com_printf!(c!("System info settings:\n"));
    Info_Print(Cvar_InfoString(CVAR_SYSTEMINFO));
    Ok(())
}

/// Examine all a users info strings FIXME: move to game
pub unsafe fn SV_DumpUser_f() -> ComResult<()> {
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c!("Server is not running.\n"));
        return Ok(());
    }

    if Cmd_Argc() != 2 {
        com_printf!(c!("Usage: info <userid>\n"));
        return Ok(());
    }

    let st = state();
    let Some(cl) = SV_GetPlayerByName(st) else {
        return Ok(());
    };

    com_printf!(c!("userinfo\n"));
    com_printf!(c!("--------\n"));
    Info_Print(st.svs.clients[cl].userinfo.as_ptr());
    Ok(())
}

pub unsafe fn SV_KillServer_f() -> ComResult<()> {
    SV_Shutdown(c!("killserver") as *mut c_char)?;
    Ok(())
}

//===========================================================

pub(crate) unsafe fn SV_AddOperatorCommands() {
    let st = state();
    if st.operator_commands {
        return;
    }
    st.operator_commands = true;

    cmd_add_command(c!("heartbeat"), Some(SV_Heartbeat_f));
    cmd_add_command(c!("kick"), Some(SV_Kick_f));
    cmd_add_command(c!("banUser"), Some(SV_Ban_f));
    cmd_add_command(c!("banClient"), Some(SV_BanNum_f));
    cmd_add_command(c!("clientkick"), Some(SV_KickNum_f));
    cmd_add_command(c!("status"), Some(SV_Status_f));
    cmd_add_command(c!("serverinfo"), Some(SV_Serverinfo_f));
    cmd_add_command(c!("systeminfo"), Some(SV_Systeminfo_f));
    cmd_add_command(c!("dumpuser"), Some(SV_DumpUser_f));
    cmd_add_command(c!("map_restart"), Some(SV_MapRestart_f));
    cmd_add_command(c!("sectorlist"), Some(SV_SectorList_f));
    cmd_add_command(c!("map"), Some(SV_Map_f));
    // #ifndef PRE_RELEASE_DEMO: the build never defines it
    cmd_add_command(c!("devmap"), Some(SV_Map_f));
    cmd_add_command(c!("spmap"), Some(SV_Map_f));
    cmd_add_command(c!("spdevmap"), Some(SV_Map_f));
    cmd_add_command(c!("killserver"), Some(SV_KillServer_f));
    if com_dedicated.get().integer() != 0 {
        cmd_add_command(c!("say"), Some(SV_ConSay_f));
    }
}

pub(crate) unsafe fn SV_RemoveOperatorCommands() {
    // #if 0 in the C: removing these won't let the server start again
}
