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

use q3core::cstr_raw::cstr;
use q3shared::error::ComResult;
use q3shared::libc::c_atoi;
use q3shared::q_shared::{Q_CleanStr, Q_strcat, Q_stricmp, Q_stricmpn, Q_strncpyz, ShortSwap};
use qcommon::cmd::{Cmd_AddCommand, Cmd_Argc, Cmd_Args, Cmd_Argv};
use qcommon::common::{com_dedicated, com_frameTime, com_sv_running, Info_Print};
use qcommon::cvar::{
    Cvar_Get, Cvar_InfoString, Cvar_Set, Cvar_SetLatched, Cvar_SetValue, Cvar_VariableString, Cvar_VariableValue,
};
use qcommon::files::FS_ReadFile;
use qcommon::net_chan::{NET_AdrToString, NET_StringToAdr, NA_BAD, NA_BOT, NA_LOOPBACK, NS_SERVER};
use std::ffi::{c_char, c_int, CStr};
use std::sync::atomic::Ordering::Relaxed;

use crate::state::{enter, ServerState, SvState};
use crate::sv_client::{SV_ClientEnterWorld, SV_DropClient};
use crate::sv_game::{game_client_connect, game_run_frame, SV_RestartGameProgs};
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
pub(crate) fn SV_GetPlayerByName(sv: &ServerState) -> Option<usize> {
    let mut cleanName = [0 as c_char; 64];

    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        return None;
    }

    if Cmd_Argc() < 2 {
        com_printf!(c"No player specified.\n".as_ptr());
        return None;
    }

    let s = Cmd_Argv(1);

    // check for a name match
    for (i, c) in sv.svs.clients.iter().enumerate().take(maxclients()) {
        if c.state == 0 {
            continue;
        }
        if Q_stricmp(cstr(&c.name), &s) == 0 {
            return Some(i);
        }

        Q_strncpyz(&mut cleanName, cstr(&c.name));
        Q_CleanStr(&mut cleanName);
        if Q_stricmp(cstr(&cleanName), &s) == 0 {
            return Some(i);
        }
    }

    com_printf!(c"Player %s is not on the server\n".as_ptr(), s.as_ptr());

    None
}

/// Returns the player with idnum from Cmd_Argv(1)
pub(crate) fn SV_GetPlayerByNum(sv: &ServerState) -> Option<usize> {
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        return None;
    }

    if Cmd_Argc() < 2 {
        com_printf!(c"No player specified.\n".as_ptr());
        return None;
    }

    let s = Cmd_Argv(1);

    if s.to_bytes().iter().any(|b| !b.is_ascii_digit()) {
        com_printf!(c"Bad slot number: %s\n".as_ptr(), s.as_ptr());
        return None;
    }
    let idnum = c_atoi(&s);
    if idnum < 0 || idnum >= sv_maxclients.get().integer() {
        com_printf!(c"Bad client slot: %i\n".as_ptr(), idnum);
        return None;
    }

    if sv.svs.clients[idnum as usize].state == 0 {
        com_printf!(c"Client %i is not active\n".as_ptr(), idnum);
        return None;
    }
    Some(idnum as usize)
}

//=========================================================

/// Restart the server on a different map
pub fn SV_Map_f() -> ComResult<()> {
    let mut guard = enter();
    let sv = &mut *guard;
    let mut expanded = [0 as c_char; MAX_QPATH as usize];
    let mut mapname = [0 as c_char; MAX_QPATH as usize];
    let cheat: bool;
    let killBots: c_int;

    let map = Cmd_Argv(1);

    // make sure the level exists before trying to change, so that
    // a typo at the server console won't end the game
    com_sprintf!(&mut expanded, c"maps/%s.bsp", map);
    if FS_ReadFile(cstr(&expanded))?.is_none() {
        com_printf!(c"Can't find map %s\n".as_ptr(), expanded.as_ptr());
        return Ok(());
    }

    // force latched values to get set
    Cvar_Get(c"g_gametype", c"0", CVAR_SERVERINFO | CVAR_USERINFO | CVAR_LATCH)?;

    let cmd = Cmd_Argv(0);
    if Q_stricmpn(&cmd, c"sp", 2) == 0 {
        Cvar_SetValue(c"g_gametype", GT_SINGLE_PLAYER as f32)?;
        Cvar_SetValue(c"g_doWarmup", 0.0)?;
        // may not set sv_maxclients directly, always set latched
        Cvar_SetLatched(c"sv_maxclients", c"8")?;
        // cmd += 2;
        cheat = false;
        killBots = 1;
    } else {
        if Q_stricmp(&cmd, c"devmap") == 0 || Q_stricmp(&cmd, c"spdevmap") == 0 {
            cheat = true;
            killBots = 1;
        } else {
            cheat = false;
            killBots = 0;
        }
        if sv_gametype.get().integer() == GT_SINGLE_PLAYER as c_int {
            Cvar_SetValue(c"g_gametype", GT_FFA as f32)?;
        }
    }

    // save the map name here cause on a map restart we reload the q3config.cfg
    // and thus nuke the arguments of the map command
    Q_strncpyz(&mut mapname, &map);

    // start up the map
    SV_SpawnServer(sv, cstr(&mapname), killBots)?;

    // set the cheat value
    // if the level was started with "map <levelname>", then
    // cheats will not be allowed.  If started with "devmap <levelname>"
    // then cheats will be allowed
    if cheat {
        Cvar_Set(c"sv_cheats", c"1")?;
    } else {
        Cvar_Set(c"sv_cheats", c"0")?;
    }
    Ok(())
}

/// Completely restarts a level, but doesn't send a new gamestate to the clients.
/// This allows fair starts with variable load times.
pub fn SV_MapRestart_f() -> ComResult<()> {
    let mut guard = enter();
    let sv = &mut *guard;
    // make sure we aren't restarting twice in the same frame
    if com_frameTime.load(Relaxed) == sv.sv.serverId {
        return Ok(());
    }

    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c"Server is not running.\n".as_ptr());
        return Ok(());
    }

    if sv.sv.restartTime != 0 {
        return Ok(());
    }

    let delay = if Cmd_Argc() > 1 { c_atoi(&Cmd_Argv(1)) } else { 5 };
    if delay != 0 && Cvar_VariableValue(c"g_doWarmup") == 0.0 {
        sv.sv.restartTime = sv.svs.time.wrapping_add(delay.wrapping_mul(1000));
        let t = sv.sv.restartTime;
        SV_SetConfigstring(sv, CS_WARMUP, &va!(c"%i", t))?;
        return Ok(());
    }

    // check for changes in variables that can't just be restarted
    // check for maxclients change
    if sv_maxclients.get().modified() || sv_gametype.get().modified() {
        let mut mapname = [0 as c_char; MAX_QPATH as usize];

        com_printf!(c"variable change -- restarting.\n".as_ptr());
        // restart the map the slow way
        Q_strncpyz(&mut mapname, &Cvar_VariableString(c"mapname"));

        SV_SpawnServer(sv, cstr(&mapname), 0)?;
        return Ok(());
    }

    // toggle the server bit so clients can detect that a
    // map_restart has happened
    sv.svs.snapFlagServerBit ^= SNAPFLAG_SERVERCOUNT;

    // generate a new serverid
    // TTimo - don't update restartedserverId there, otherwise we won't deal correctly with multiple map_restart
    sv.sv.serverId = com_frameTime.load(Relaxed);
    Cvar_Set(c"sv_serverid", &va!(c"%i", sv.sv.serverId))?;

    // reset all the vm data in place without changing memory allocation
    // note that we do NOT set sv.state = SS_LOADING, so configstrings that
    // had been changed from their default values will generate broadcast updates
    sv.sv.state = SvState::Loading;
    sv.sv.restarting = true;

    SV_RestartGameProgs(sv)?;

    // run a few frames to allow everything to settle
    for _i in 0..3 {
        let t = sv.svs.time;
        game_run_frame(sv, t)?;
        sv.svs.time = sv.svs.time.wrapping_add(100);
    }

    sv.sv.state = SvState::Game;
    sv.sv.restarting = false;

    // connect and begin all the clients
    for i in 0..maxclients() {
        let client = &sv.svs.clients[i];

        // send the new gamestate to all connected clients
        if client.state < CS_CONNECTED {
            continue;
        }

        let isBot = client.netchan.remoteAddress.type_ == NA_BOT;

        // add the map_restart command
        SV_AddServerCommand(sv, i, c"map_restart\n")?;

        // connect the client again, without the firstTime flag
        let denied = game_client_connect(sv, i as c_int, false, isBot)?;
        if let Some(denied) = &denied {
            // this generally shouldn't happen, because the client
            // was connected before the level change
            SV_DropClient(sv, i, denied)?;
            com_printf!(c"SV_MapRestart_f(%d): dropped client %i - denied!\n".as_ptr(), delay, i as c_int); // bk010125
            continue;
        }

        let client = &mut sv.svs.clients[i];
        client.state = CS_ACTIVE;

        let cmd = client.lastUsercmd;
        SV_ClientEnterWorld(sv, i, &cmd)?;
    }

    // run another frame to allow things to look at all the players
    let t = sv.svs.time;
    game_run_frame(sv, t)?;
    sv.svs.time = sv.svs.time.wrapping_add(100);
    Ok(())
}

//===============================================================

/// `cl->lastPacketTime = svs.time` after a kick.
fn kicked(sv: &mut ServerState, cl: usize) {
    let time = sv.svs.time;
    sv.svs.clients[cl].lastPacketTime = time;
}

/// Kick a user off of the server  FIXME: move to game
pub fn SV_Kick_f() -> ComResult<()> {
    let mut guard = enter();
    let sv = &mut *guard;
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c"Server is not running.\n".as_ptr());
        return Ok(());
    }

    if Cmd_Argc() != 2 {
        com_printf!(c"Usage: kick <player name>\nkick all = kick everyone\nkick allbots = kick all bots\n".as_ptr());
        return Ok(());
    }

    let Some(cl) = SV_GetPlayerByName(sv) else {
        if Q_stricmp(&Cmd_Argv(1), c"all") == 0 {
            for i in 0..maxclients() {
                let cl = &sv.svs.clients[i];
                if cl.state == 0 {
                    continue;
                }
                if cl.netchan.remoteAddress.type_ == NA_LOOPBACK {
                    continue;
                }
                SV_DropClient(sv, i, c"was kicked")?;
                kicked(sv, i); // in case there is a funny zombie
            }
        } else if Q_stricmp(&Cmd_Argv(1), c"allbots") == 0 {
            for i in 0..maxclients() {
                let cl = &sv.svs.clients[i];
                if cl.state == 0 {
                    continue;
                }
                if cl.netchan.remoteAddress.type_ != NA_BOT {
                    continue;
                }
                SV_DropClient(sv, i, c"was kicked")?;
                kicked(sv, i); // in case there is a funny zombie
            }
        }
        return Ok(());
    };
    if sv.svs.clients[cl].netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(&mut *sv, None, c"print \"%s\"", c"Cannot kick host player\n".as_ptr())?;
        return Ok(());
    }

    SV_DropClient(sv, cl, c"was kicked")?;
    kicked(sv, cl); // in case there is a funny zombie;
    Ok(())
}

/// Resolve the authorize server once and send it "banUser <ip>" for cl:
/// the shared tail of SV_Ban_f and SV_BanNum_f.
fn ban_through_authorize_server(sv: &mut ServerState, cl: usize) {
    let svs = &mut sv.svs;
    let authorize_server_name = CStr::from_bytes_with_nul(AUTHORIZE_SERVER_NAME).unwrap_or(c"");
    // look up the authorize server's IP
    if svs.authorizeAddress.ip[0] == 0 && svs.authorizeAddress.type_ != NA_BAD {
        com_printf!(c"Resolving %s\n".as_ptr(), authorize_server_name.as_ptr());
        let Some(adr) = NET_StringToAdr(authorize_server_name) else {
            com_printf!(c"Couldn't resolve address\n".as_ptr());
            return;
        };
        svs.authorizeAddress = adr;
        svs.authorizeAddress.port = ShortSwap(PORT_AUTHORIZE as i16) as u16;
        com_printf!(
            c"%s resolved to %i.%i.%i.%i:%i\n".as_ptr(),
            authorize_server_name.as_ptr(),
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
            c"banUser %i.%i.%i.%i".as_ptr(),
            ip[0] as c_int,
            ip[1] as c_int,
            ip[2] as c_int,
            ip[3] as c_int,
        );
        com_printf!(c"%s was banned from coming back\n".as_ptr(), cl.name.as_ptr());
    }
}

/// Ban a user from being able to play on this server through the auth
/// server
pub fn SV_Ban_f() -> ComResult<()> {
    let mut guard = enter();
    let sv = &mut *guard;
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c"Server is not running.\n".as_ptr());
        return Ok(());
    }

    if Cmd_Argc() != 2 {
        com_printf!(c"Usage: banUser <player name>\n".as_ptr());
        return Ok(());
    }

    let Some(cl) = SV_GetPlayerByName(sv) else {
        return Ok(());
    };

    if sv.svs.clients[cl].netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(&mut *sv, None, c"print \"%s\"", c"Cannot kick host player\n".as_ptr())?;
        return Ok(());
    }

    ban_through_authorize_server(sv, cl);
    Ok(())
}

/// Ban a user from being able to play on this server through the auth
/// server
pub fn SV_BanNum_f() -> ComResult<()> {
    let mut guard = enter();
    let sv = &mut *guard;
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c"Server is not running.\n".as_ptr());
        return Ok(());
    }

    if Cmd_Argc() != 2 {
        com_printf!(c"Usage: banClient <client number>\n".as_ptr());
        return Ok(());
    }

    let Some(cl) = SV_GetPlayerByNum(sv) else {
        return Ok(());
    };
    if sv.svs.clients[cl].netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(&mut *sv, None, c"print \"%s\"", c"Cannot kick host player\n".as_ptr())?;
        return Ok(());
    }

    ban_through_authorize_server(sv, cl);
    Ok(())
}

/// Kick a user off of the server  FIXME: move to game
pub fn SV_KickNum_f() -> ComResult<()> {
    let mut guard = enter();
    let sv = &mut *guard;
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c"Server is not running.\n".as_ptr());
        return Ok(());
    }

    if Cmd_Argc() != 2 {
        com_printf!(c"Usage: kicknum <client number>\n".as_ptr());
        return Ok(());
    }

    let Some(cl) = SV_GetPlayerByNum(sv) else {
        return Ok(());
    };
    if sv.svs.clients[cl].netchan.remoteAddress.type_ == NA_LOOPBACK {
        SV_SendServerCommand!(&mut *sv, None, c"print \"%s\"", c"Cannot kick host player\n".as_ptr())?;
        return Ok(());
    }

    SV_DropClient(sv, cl, c"was kicked")?;
    kicked(sv, cl); // in case there is a funny zombie;
    Ok(())
}

pub fn SV_Status_f() -> ComResult<()> {
    let guard = enter();
    let sv: &ServerState = &guard;
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c"Server is not running.\n".as_ptr());
        return Ok(());
    }

    com_printf!(c"map: %s\n".as_ptr(), sv_mapname.get().string().as_ptr());

    com_printf!(c"num score ping name            lastmsg address               qport rate\n".as_ptr());
    com_printf!(c"--- ----- ---- --------------- ------- --------------------- ----- -----\n".as_ptr());
    for (i, cl) in sv.svs.clients.iter().enumerate().take(maxclients()) {
        let i = i as c_int;
        if cl.state == 0 {
            continue;
        }
        com_printf!(c"%3i ".as_ptr(), i);
        let ps = sv.game_client(i);
        com_printf!(c"%5i ".as_ptr(), ps.persistant[PERS_SCORE as usize]);

        if cl.state == CS_CONNECTED {
            com_printf!(c"CNCT ".as_ptr());
        } else if cl.state == CS_ZOMBIE {
            com_printf!(c"ZMBI ".as_ptr());
        } else {
            let ping = if cl.ping < 9999 { cl.ping } else { 9999 };
            com_printf!(c"%4i ".as_ptr(), ping);
        }

        com_printf!(c"%s".as_ptr(), cl.name.as_ptr());
        // TTimo adding a ^7 to reset the color
        // NOTE: colored names in status breaks the padding (WONTFIX)
        com_printf!(c"^7".as_ptr());
        let l = (16usize).wrapping_sub(cstr(&cl.name).to_bytes().len()) as c_int;
        for _j in 0..l {
            com_printf!(c" ".as_ptr());
        }

        com_printf!(c"%7i ".as_ptr(), sv.svs.time.wrapping_sub(cl.lastPacketTime));

        let s = NET_AdrToString(cl.netchan.remoteAddress);
        com_printf!(c"%s".as_ptr(), s.as_ptr());
        let l = (22usize).wrapping_sub(s.to_bytes().len()) as c_int;
        for _j in 0..l {
            com_printf!(c" ".as_ptr());
        }

        com_printf!(c"%5i".as_ptr(), cl.netchan.qport);

        com_printf!(c" %5i".as_ptr(), cl.rate);

        com_printf!(c"\n".as_ptr());
    }
    com_printf!(c"\n".as_ptr());
    Ok(())
}

pub fn SV_ConSay_f() -> ComResult<()> {
    let mut guard = enter();
    let sv = &mut *guard;
    let mut text = [0 as c_char; 1024];

    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c"Server is not running.\n".as_ptr());
        return Ok(());
    }

    if Cmd_Argc() < 2 {
        return Ok(());
    }

    Q_strncpyz(&mut text, c"console: ");
    let args = Cmd_Args();
    let mut p = args.to_bytes();

    if p.first() == Some(&b'"') {
        // skip the opening quote, drop the closing character
        p = &p[1..];
        p = &p[..p.len().saturating_sub(1)];
    }

    // (the arguments hold no NUL)
    let p = std::ffi::CString::new(p).unwrap_or_default();
    Q_strcat(&mut text, &p);

    SV_SendServerCommand!(&mut *sv, None, c"chat \"%s\n\"", text.as_ptr())?;
    Ok(())
}

/// SV_Heartbeat_f for the callers that hold the state
pub(crate) fn SV_Heartbeat(sv: &mut ServerState) {
    sv.svs.nextHeartbeatTime = -9999999;
}

/// Also called by SV_DropClient, SV_DirectConnect, and SV_SpawnServer
/// (which hold the state and call [`SV_Heartbeat`])
pub fn SV_Heartbeat_f() -> ComResult<()> {
    SV_Heartbeat(&mut enter());
    Ok(())
}

/// Examine the serverinfo string
pub fn SV_Serverinfo_f() -> ComResult<()> {
    com_printf!(c"Server info settings:\n".as_ptr());
    Info_Print(&Cvar_InfoString(CVAR_SERVERINFO));
    Ok(())
}

/// Examine or change the serverinfo string
pub fn SV_Systeminfo_f() -> ComResult<()> {
    com_printf!(c"System info settings:\n".as_ptr());
    Info_Print(&Cvar_InfoString(CVAR_SYSTEMINFO));
    Ok(())
}

/// Examine all a users info strings FIXME: move to game
pub fn SV_DumpUser_f() -> ComResult<()> {
    // make sure server is running
    if com_sv_running.get().integer() == 0 {
        com_printf!(c"Server is not running.\n".as_ptr());
        return Ok(());
    }

    if Cmd_Argc() != 2 {
        com_printf!(c"Usage: info <userid>\n".as_ptr());
        return Ok(());
    }

    let guard = enter();
    let sv: &ServerState = &guard;
    let Some(cl) = SV_GetPlayerByName(sv) else {
        return Ok(());
    };

    com_printf!(c"userinfo\n".as_ptr());
    com_printf!(c"--------\n".as_ptr());
    Info_Print(cstr(&sv.svs.clients[cl].userinfo));
    Ok(())
}

pub fn SV_KillServer_f() -> ComResult<()> {
    let mut guard = enter();
    SV_Shutdown(&mut guard, Some(c"killserver"))?;
    Ok(())
}

/// sectorlist as a command: it reads the state
fn SV_SectorList_cmd() -> ComResult<()> {
    let guard = enter();
    SV_SectorList_f(&guard)
}

//===========================================================

pub(crate) fn SV_AddOperatorCommands(sv: &mut ServerState) {
    if sv.operator_commands {
        return;
    }
    sv.operator_commands = true;

    Cmd_AddCommand(c"heartbeat", SV_Heartbeat_f);
    Cmd_AddCommand(c"kick", SV_Kick_f);
    Cmd_AddCommand(c"banUser", SV_Ban_f);
    Cmd_AddCommand(c"banClient", SV_BanNum_f);
    Cmd_AddCommand(c"clientkick", SV_KickNum_f);
    Cmd_AddCommand(c"status", SV_Status_f);
    Cmd_AddCommand(c"serverinfo", SV_Serverinfo_f);
    Cmd_AddCommand(c"systeminfo", SV_Systeminfo_f);
    Cmd_AddCommand(c"dumpuser", SV_DumpUser_f);
    Cmd_AddCommand(c"map_restart", SV_MapRestart_f);
    Cmd_AddCommand(c"sectorlist", SV_SectorList_cmd);
    Cmd_AddCommand(c"map", SV_Map_f);
    // #ifndef PRE_RELEASE_DEMO: the build never defines it
    Cmd_AddCommand(c"devmap", SV_Map_f);
    Cmd_AddCommand(c"spmap", SV_Map_f);
    Cmd_AddCommand(c"spdevmap", SV_Map_f);
    Cmd_AddCommand(c"killserver", SV_KillServer_f);
    if com_dedicated.get().integer() != 0 {
        Cmd_AddCommand(c"say", SV_ConSay_f);
    }
}

pub(crate) fn SV_RemoveOperatorCommands() {
    // #if 0 in the C: removing these won't let the server start again
}
