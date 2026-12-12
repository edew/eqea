//! sv_main.c: the server's globals and cvars, reliable server commands,
//! the master server heartbeat, the connectionless packets (status, info,
//! rcon, connect), routing a sequenced packet to its client, pings,
//! timeouts and the server frame.
//!
//! Nothing here is undefined in the C for the inputs it gets: the status
//! and info strings are bounded the way the C bounds them (the
//! `Cvar_InfoString` result fits `infostring`, the player lines are checked
//! against `status`), and `Cmd_Cmd()` for an "rcon" packet is at least the
//! four characters of the command name, so `cmd_aux += 4` stays in it.
//!
//! The globals are crate::state's (`svs`, `sv` and `gvm` are
//! [`ServerState`]'s, `SVC_RemoteCommand`'s `lasttime` and
//! `SV_MasterHeartbeat`'s `adr` too). The rcon redirect's address is
//! [`REDIRECT`], apart from them: Com_Printf flushes it from anywhere, with
//! the server's state borrowed.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::atomic::Ordering::Relaxed;

use q3core::cstr_raw::cstr;
use q3shared::cvar::CvarCell;
use q3shared::global::Global;
use q3shared::q_shared::{Info_SetValueForKey, Info_ValueForKey, Q_strcat, Q_strncpyz, Q_stricmp, ShortSwap};
use qcommon::cmd::{Cbuf_AddText, Cmd_Argv, Cmd_Cmd, Cmd_ExecuteString, Cmd_TokenizeString};
use qcommon::common::{
    cl_paused, com_dedicated, com_speeds, com_sv_running, sv_paused, time_game, Com_BeginRedirect, Com_EndRedirect,
    Com_Milliseconds,
};
use qcommon::cvar::{
    cvar_modifiedFlags, Cvar_InfoString, Cvar_InfoString_Big, Cvar_Set, Cvar_VariableString, Cvar_VariableValue,
};
use qcommon::huffman::Huff_Decompress;
use qcommon::msg::{MSG_BeginReadingOOB, MSG_ReadLong, MSG_ReadShort, MSG_ReadStringLine};
use qcommon::net_chan::{NET_AdrToString, NET_CompareBaseAdr, NET_StringToAdr, NA_BOT, NS_SERVER};

use crate::engine::{NET_Sleep, Sys_Milliseconds};
use crate::state::{park, ServerState};
use crate::sv_bot::SV_BotFrame;
use crate::sv_client::{
    SV_AuthorizeIpPacket, SV_DirectConnect, SV_DropClient, SV_ExecuteClientMessage, SV_GetChallenge,
};
use crate::sv_game::game_run_frame;
use crate::sv_init::{SV_SetConfigstring, SV_Shutdown};
use crate::sv_net_chan::SV_Netchan_Process;
use crate::sv_snapshot::SV_SendClientMessages;
use q3types::*;

pub(crate) static sv_fps: CvarCell = CvarCell::new(); // time rate for running non-clients
pub(crate) static sv_timeout: CvarCell = CvarCell::new(); // seconds without any message
pub(crate) static sv_zombietime: CvarCell = CvarCell::new(); // seconds to sink messages after disconnect
pub(crate) static sv_rconPassword: CvarCell = CvarCell::new(); // password for remote server commands
pub(crate) static sv_privatePassword: CvarCell = CvarCell::new(); // password for the privateClient slots
pub(crate) static sv_allowDownload: CvarCell = CvarCell::new();
pub static sv_maxclients: CvarCell = CvarCell::new();

pub(crate) static sv_privateClients: CvarCell = CvarCell::new(); // number of clients reserved for password
pub(crate) static sv_hostname: CvarCell = CvarCell::new();
pub(crate) static sv_master: [CvarCell; MAX_MASTER_SERVERS as usize] =
    [const { CvarCell::new() }; MAX_MASTER_SERVERS as usize]; // master server ip address
pub(crate) static sv_reconnectlimit: CvarCell = CvarCell::new(); // minimum seconds between connect messages
pub(crate) static sv_padPackets: CvarCell = CvarCell::new(); // add nop bytes to messages
pub(crate) static sv_killserver: CvarCell = CvarCell::new(); // menu system can set to 1 to shut server down
pub(crate) static sv_mapname: CvarCell = CvarCell::new();
pub(crate) static sv_mapChecksum: CvarCell = CvarCell::new();
pub(crate) static sv_serverid: CvarCell = CvarCell::new();
pub(crate) static sv_maxRate: CvarCell = CvarCell::new();
pub(crate) static sv_minPing: CvarCell = CvarCell::new();
pub(crate) static sv_maxPing: CvarCell = CvarCell::new();
pub(crate) static sv_gametype: CvarCell = CvarCell::new();
pub(crate) static sv_pure: CvarCell = CvarCell::new();
pub(crate) static sv_floodProtect: CvarCell = CvarCell::new();
pub(crate) static sv_lanForceRate: CvarCell = CvarCell::new(); // dedicated 1 (LAN) server forces local client rates to 99999 (bug #491)
pub(crate) static sv_strictAuth: CvarCell = CvarCell::new();

/// The client slots the loops over `svs.clients` go through:
/// sv_maxclients, as many as there are.
pub(crate) fn maxclients() -> usize {
    sv_maxclients.get().integer().max(0) as usize
}


/*
=============================================================================

EVENT MESSAGES

=============================================================================
*/

/// Converts newlines to "\n" so a line prints nicer
pub fn SV_ExpandNewlines(in_: &CStr) -> [c_char; 1024] {
    let mut string = [0 as c_char; 1024];
    let mut l: usize = 0;
    for &b in in_.to_bytes() {
        if l >= 1024 - 3 {
            break;
        }
        if b == b'\n' {
            string[l] = b'\\' as c_char;
            l += 1;
            string[l] = b'n' as c_char;
            l += 1;
        } else {
            string[l] = b as c_char;
            l += 1;
        }
    }
    string[l] = 0;

    string
}

/// The given command will be transmitted to the client, and is guaranteed to
/// not have future snapshot_t executed before it is executed
pub(crate) fn SV_AddServerCommand(sv: &mut ServerState, cl: usize, cmd: &CStr) -> ComResult<()> {
    let client = &mut sv.svs.clients[cl];
    client.reliableSequence = client.reliableSequence.wrapping_add(1);
    // if we would be losing an old command that hasn't been acknowledged,
    // we must drop the connection
    // we check == instead of >= so a broadcast print added by SV_DropClient()
    // doesn't cause a recursive drop client
    if client.reliableSequence.wrapping_sub(client.reliableAcknowledge) == MAX_RELIABLE_COMMANDS + 1 {
        com_printf!(c"===== pending server commands =====\n".as_ptr());
        let mut i = client.reliableAcknowledge.wrapping_add(1);
        while i <= client.reliableSequence {
            com_printf!(
                c"cmd %5d: %s\n".as_ptr(),
                i,
                client.reliableCommands[(i & (MAX_RELIABLE_COMMANDS - 1)) as usize].as_ptr()
            );
            i = i.wrapping_add(1);
        }
        com_printf!(c"cmd %5d: %s\n".as_ptr(), i, cmd.as_ptr());
        SV_DropClient(sv, cl, c"Server command overflow")?;
        return Ok(());
    }
    let index = (client.reliableSequence & (MAX_RELIABLE_COMMANDS - 1)) as usize;
    Q_strncpyz(&mut client.reliableCommands[index], cmd);
    Ok(())
}

/// Sends a reliable command string to be interpreted by
/// the client game module: "cp", "print", "chat", etc
/// A NULL client will broadcast to all clients
///
/// This is the C's function after its `vsnprintf`: `SV_SendServerCommand!`
/// (lib.rs) formats the command and calls it.
pub(crate) fn sv_send_server_command(sv: &mut ServerState, cl: Option<usize>, message: &CStr) -> ComResult<()> {
    if let Some(cl) = cl {
        SV_AddServerCommand(sv, cl, message)?;
        return Ok(());
    }

    // hack to echo broadcast prints to console
    if com_dedicated.get().integer() != 0 && message.to_bytes().starts_with(b"print") {
        com_printf!(c"broadcast: %s\n".as_ptr(), SV_ExpandNewlines(message).as_ptr());
    }

    // send the data to all relevent clients
    for j in 0..maxclients().min(sv.svs.clients.len()) {
        if sv.svs.clients[j].state >= CS_PRIMED {
            SV_AddServerCommand(sv, j, message)?;
        }
    }
    Ok(())
}

/*
==============================================================================

MASTER SERVER FUNCTIONS

==============================================================================
*/

pub(crate) const HEARTBEAT_MSEC: c_int = 300 * 1000;
pub(crate) const HEARTBEAT_GAME: &CStr = c"QuakeArena-1";

/// Send a message to the masters every few minutes to
/// let it know we are alive, and log information.
/// We will also have a heartbeat sent when a server
/// changes from empty to non-empty, and full to non-full,
/// but not on every player enter or exit.
pub(crate) fn SV_MasterHeartbeat(sv: &mut ServerState) -> ComResult<()> {
    let ServerState { svs, master_adr: adr, .. } = sv;

    // "dedicated 1" is for lan play, "dedicated 2" is for inet public play
    if com_dedicated.try_get().is_none() || com_dedicated.get().integer() != 2 {
        return Ok(()); // only dedicated servers send heartbeats
    }

    // if not time yet, don't send anything
    if svs.time < svs.nextHeartbeatTime {
        return Ok(());
    }
    svs.nextHeartbeatTime = svs.time.wrapping_add(HEARTBEAT_MSEC);

    // send to group masters
    for i in 0..MAX_MASTER_SERVERS as usize {
        let m = sv_master[i].get();
        if m.string_eq(c"") {
            continue;
        }

        // see if we haven't already resolved the name
        // resolving usually causes hitches on win95, so only
        // do it when needed
        if m.modified() {
            m.set_modified(false);

            let string = m.string();
            com_printf!(c"Resolving %s\n".as_ptr(), string.as_ptr());
            match NET_StringToAdr(&string) {
                Some(a) => adr[i] = a,
                None => {
                    // if the address failed to resolve, clear it
                    // so we don't take repeated dns hits
                    com_printf!(c"Couldn't resolve address: %s\n".as_ptr(), string.as_ptr());
                    Cvar_Set(m.name(), c"")?;
                    m.set_modified(false);
                    continue;
                }
            }
            // (the C's strstr has its arguments the other way round: the
            // string is found in ":" only if it is ":" itself)
            if !m.string_eq(c":") {
                adr[i].port = ShortSwap(PORT_MASTER as i16) as u16;
            }
            let a = &adr[i];
            com_printf!(
                c"%s resolved to %i.%i.%i.%i:%i\n".as_ptr(),
                string.as_ptr(),
                a.ip[0] as c_int,
                a.ip[1] as c_int,
                a.ip[2] as c_int,
                a.ip[3] as c_int,
                ShortSwap(a.port as i16) as c_int,
            );
        }

        com_printf!(c"Sending heartbeat to %s\n".as_ptr(), m.string().as_ptr());
        // this command should be changed if the server info / status format
        // ever incompatably changes
        net_out_of_band_print!(NS_SERVER, adr[i], c"heartbeat %s\n".as_ptr(), HEARTBEAT_GAME.as_ptr());
    }
    Ok(())
}

/// Informs all masters that this server is going down
pub(crate) fn SV_MasterShutdown(sv: &mut ServerState) -> ComResult<()> {
    // send a hearbeat right now
    sv.svs.nextHeartbeatTime = -9999;
    SV_MasterHeartbeat(sv)?;

    // send it again to minimize chance of drops
    sv.svs.nextHeartbeatTime = -9999;
    SV_MasterHeartbeat(sv)?;

    // when the master tries to poll the server, it won't respond, so
    // it will be removed from the list
    Ok(())
}

/*
==============================================================================

CONNECTIONLESS COMMANDS

==============================================================================
*/

/// Responds with all the info that qplug or qspy can see about the server
/// and all connected players.  Used for getting detailed information after
/// the simple info query.
pub(crate) fn SVC_Status(sv: &ServerState, from: netadr_t) {
    let mut player = [0 as c_char; 1024];
    let mut status = [0 as c_char; MAX_MSGLEN as usize];
    let mut infostring = [0 as c_char; MAX_INFO_STRING as usize];

    // ignore if we are in single player
    if Cvar_VariableValue(c"g_gametype") == GT_SINGLE_PLAYER as f32 {
        return;
    }

    Q_strncpyz(&mut infostring, &Cvar_InfoString(CVAR_SERVERINFO));

    // echo back the parameter to status. so master servers can use it as a challenge
    // to prevent timed spoofed reply packets that add ghost servers
    Info_SetValueForKey(&mut infostring, c"challenge", &Cmd_Argv(1));

    // add "demo" to the sv_keywords if restricted
    if Cvar_VariableValue(c"fs_restrict") != 0.0 {
        let mut keywords = [0 as c_char; MAX_INFO_STRING as usize];

        com_sprintf!(
            &mut keywords,
            c"demo %s",
            Info_ValueForKey(cstr(&infostring), c"sv_keywords"),
        );
        Info_SetValueForKey(&mut infostring, c"sv_keywords", cstr(&keywords));
    }

    status[0] = 0;
    let mut statusLength: c_int = 0;

    for (i, cl) in sv.svs.clients.iter().enumerate().take(maxclients()) {
        if cl.state >= CS_CONNECTED {
            let ps = sv.game_client(i as c_int);
            com_sprintf!(&mut player, c"%i %i \"%s\"\n", ps.persistant[PERS_SCORE as usize], cl.ping, &cl.name);
            let line = cstr(&player).to_bytes_with_nul();
            let playerLength = (line.len() - 1) as c_int;
            if (statusLength + playerLength) as usize >= status.len() {
                break; // can't hold any more
            }
            for (d, &b) in status[statusLength as usize..].iter_mut().zip(line) {
                *d = b as c_char;
            }
            statusLength += playerLength;
        }
    }

    net_out_of_band_print!(
        NS_SERVER,
        from,
        c"statusResponse\n%s\n%s".as_ptr(),
        infostring.as_ptr(),
        status.as_ptr()
    );
}

/// Responds with a short info message that should be enough to determine
/// if a user is interested in a server to do a full status
pub(crate) fn SVC_Info(sv: &ServerState, from: netadr_t) {
    let mut infostring = [0 as c_char; MAX_INFO_STRING as usize];

    // ignore if we are in single player
    if Cvar_VariableValue(c"g_gametype") == GT_SINGLE_PLAYER as f32
        || Cvar_VariableValue(c"ui_singlePlayerActive") != 0.0
    {
        return;
    }

    // don't count privateclients
    let mut count: c_int = 0;
    let mut i = sv_privateClients.get().integer();
    while i < sv_maxclients.get().integer() {
        if usize::try_from(i).ok().and_then(|i| sv.svs.clients.get(i)).is_some_and(|c| c.state >= CS_CONNECTED) {
            count += 1;
        }
        i += 1;
    }

    infostring[0] = 0;
    let s = &mut infostring;

    // echo back the parameter to status. so servers can use it as a challenge
    // to prevent timed spoofed reply packets that add ghost servers
    Info_SetValueForKey(s, c"challenge", &Cmd_Argv(1));

    Info_SetValueForKey(s, c"protocol", &va!(c"%i", PROTOCOL_VERSION));
    Info_SetValueForKey(s, c"hostname", &sv_hostname.get().string());
    Info_SetValueForKey(s, c"mapname", &sv_mapname.get().string());
    Info_SetValueForKey(s, c"clients", &va!(c"%i", count));
    Info_SetValueForKey(
        s,
        c"sv_maxclients",
        &va!(c"%i", sv_maxclients.get().integer().wrapping_sub(sv_privateClients.get().integer())),
    );
    Info_SetValueForKey(s, c"gametype", &va!(c"%i", sv_gametype.get().integer()));
    Info_SetValueForKey(s, c"pure", &va!(c"%i", sv_pure.get().integer()));

    if sv_minPing.get().integer() != 0 {
        Info_SetValueForKey(s, c"minPing", &va!(c"%i", sv_minPing.get().integer()));
    }
    if sv_maxPing.get().integer() != 0 {
        Info_SetValueForKey(s, c"maxPing", &va!(c"%i", sv_maxPing.get().integer()));
    }
    let gamedir = Cvar_VariableString(c"fs_game");
    if !gamedir.is_empty() {
        Info_SetValueForKey(s, c"game", &gamedir);
    }

    net_out_of_band_print!(NS_SERVER, from, c"infoResponse\n%s".as_ptr(), infostring.as_ptr());
}

pub(crate) fn SV_FlushRedirect(outputbuf: &CStr) {
    let address = *REDIRECT.enter();
    net_out_of_band_print!(NS_SERVER, address, c"print\n%s".as_ptr(), outputbuf.as_ptr());
}

// TTimo - scaled down to accumulate, but not overflow anything network wise, print wise etc.
// (OOB messages are the bottleneck here)
pub(crate) const SV_OUTPUTBUF_LENGTH: usize = 1024 - 16;

/// svs.redirectAddress: where the rcon output goes (qcommon owns the
/// buffer, and flushes it to [`SV_FlushRedirect`] from anywhere, with the
/// server's state borrowed, which is why it is apart from the state).
pub(crate) static REDIRECT: Global<netadr_t> = Global::new(q3zero::zeroed());

/// An rcon packet arrived from the network.
/// Shift down the remaining args
/// Redirect all printfs
pub(crate) fn SVC_RemoteCommand(sv: &mut ServerState, from: netadr_t, _msg: &mut msg_t) -> ComResult<()> {
    let valid: bool;
    let mut remaining = [0 as c_char; 1024];

    // TTimo - https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=534
    let time = Com_Milliseconds() as u32;
    if time < sv.rcon_lasttime.wrapping_add(500) {
        return Ok(());
    }
    sv.rcon_lasttime = time;

    let password = sv_rconPassword.get().string();
    if password.is_empty() || Cmd_Argv(1) != password {
        valid = false;
        com_printf!(c"Bad rcon from %s:\n%s\n".as_ptr(), NET_AdrToString(from).as_ptr(), Cmd_Argv(2).as_ptr());
    } else {
        valid = true;
        com_printf!(c"Rcon from %s:\n%s\n".as_ptr(), NET_AdrToString(from).as_ptr(), Cmd_Argv(2).as_ptr());
    }

    // start redirecting all print outputs to the packet
    *REDIRECT.enter() = from;
    Com_BeginRedirect(SV_OUTPUTBUF_LENGTH, SV_FlushRedirect);

    if password.is_empty() {
        com_printf!(c"No rconpassword set on the server.\n".as_ptr());
    } else if !valid {
        com_printf!(c"Bad rconpassword.\n".as_ptr());
    } else {
        remaining[0] = 0;

        // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=543
        // get the command directly, "rcon <pass> <command>" to avoid quoting issues
        // extract the command by walking
        // since the cmd formatting can fuckup (amount of spaces), using a dumb step by step parsing
        let cmd = Cmd_Cmd();
        let cmd = cmd.to_bytes();
        let mut at = 4.min(cmd.len());
        while cmd.get(at) == Some(&b' ') {
            at += 1;
        }
        while at < cmd.len() && cmd[at] != b' ' {
            // password
            at += 1;
        }
        while cmd.get(at) == Some(&b' ') {
            at += 1;
        }

        Q_strcat(&mut remaining, &CString::new(&cmd[at..]).unwrap_or_default());

        // the command can be any of the server's own (and run the game)
        let line = cstr(&remaining).to_owned();
        park(sv, || Cmd_ExecuteString(&line))?;
    }

    Com_EndRedirect();
    Ok(())
}

/// A connectionless packet has four leading 0xff
/// characters to distinguish it from a game channel.
/// Clients that are in the game can still send
/// connectionless packets.
pub(crate) fn SV_ConnectionlessPacket(sv: &mut ServerState, from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
    MSG_BeginReadingOOB(msg);
    MSG_ReadLong(msg)?; // skip the -1 marker

    if msg.data.get(4..).is_some_and(|d| d.starts_with(b"connect")) {
        Huff_Decompress(msg, 12);
    }

    let s = MSG_ReadStringLine(msg)?;
    Cmd_TokenizeString(&s);

    let c = Cmd_Argv(0);
    com_dprintf!(c"SV packet %s : %s\n".as_ptr(), NET_AdrToString(from).as_ptr(), c.as_ptr());

    if Q_stricmp(&c, c"getstatus") == 0 {
        SVC_Status(sv, from);
    } else if Q_stricmp(&c, c"getinfo") == 0 {
        SVC_Info(sv, from);
    } else if Q_stricmp(&c, c"getchallenge") == 0 {
        SV_GetChallenge(sv, from)?;
    } else if Q_stricmp(&c, c"connect") == 0 {
        SV_DirectConnect(sv, from)?;
    } else if Q_stricmp(&c, c"ipAuthorize") == 0 {
        SV_AuthorizeIpPacket(sv, from);
    } else if Q_stricmp(&c, c"rcon") == 0 {
        SVC_RemoteCommand(sv, from, msg)?;
    } else if Q_stricmp(&c, c"disconnect") == 0 {
        // if a client starts up a local server, we may see some spurious
        // server disconnect messages when their new server sees our final
        // sequenced messages to the old client
    } else {
        com_dprintf!(c"bad connectionless packet from %s:\n%s\n".as_ptr(), NET_AdrToString(from).as_ptr(), s.as_ptr());
    }
    Ok(())
}

//============================================================================

pub fn SV_PacketEvent(sv: &mut ServerState, from: netadr_t, msg: &mut msg_t) -> ComResult<()> {
    // check for connectionless packet (0xffffffff) first
    if msg.cursize >= 4 && msg.data.first_chunk::<4>().is_some_and(|b| i32::from_ne_bytes(*b) == -1) {
        SV_ConnectionlessPacket(sv, from, msg)?;
        return Ok(());
    }

    // read the qport out of the message so we can fix up
    // stupid address translating routers
    MSG_BeginReadingOOB(msg);
    MSG_ReadLong(msg)?; // sequence number
    let qport = MSG_ReadShort(msg)? & 0xffff;

    // find which client the message is from
    for i in 0..maxclients().min(sv.svs.clients.len()) {
        let time = sv.svs.time;
        let c = &mut sv.svs.clients[i];
        if c.state == CS_FREE {
            continue;
        }
        if NET_CompareBaseAdr(from, c.netchan.remoteAddress) == 0 {
            continue;
        }
        // it is possible to have multiple clients from a single IP
        // address, so they are differentiated by the qport variable
        if c.netchan.qport != qport {
            continue;
        }

        // the IP port can't be used to differentiate them, because
        // some address translating routers periodically change UDP
        // port assignments
        if c.netchan.remoteAddress.port != from.port {
            com_printf!(c"SV_PacketEvent: fixing up a translated port\n".as_ptr());
            c.netchan.remoteAddress.port = from.port;
        }

        // make sure it is a valid, in sequence packet
        if SV_Netchan_Process(c, msg)? != 0 {
            // zombie clients still need to do the Netchan_Process
            // to make sure they don't need to retransmit the final
            // reliable message, but they don't do any other processing
            if c.state != CS_ZOMBIE {
                c.lastPacketTime = time; // don't timeout
                SV_ExecuteClientMessage(sv, i, msg)?;
            }
        }
        return Ok(());
    }

    // if we received a sequenced packet from an address we don't recognize,
    // send an out of band disconnect packet to it
    net_out_of_band_print!(NS_SERVER, from, c"disconnect".as_ptr());
    Ok(())
}

/// Updates the cl->ping variables
pub(crate) fn SV_CalcPings(sv: &mut ServerState) {
    for i in 0..maxclients().min(sv.svs.clients.len()) {
        let cl = &sv.svs.clients[i];
        if cl.state != CS_ACTIVE {
            sv.svs.clients[i].ping = 999;
            continue;
        }
        let Some(ent) = cl.gentity else {
            sv.svs.clients[i].ping = 999;
            continue;
        };
        if sv.gentity(ent as c_int).r.svFlags & SVF_BOT != 0 {
            sv.svs.clients[i].ping = 0;
            continue;
        }

        let mut total: c_int = 0;
        let mut count: c_int = 0;
        for frame in &cl.frames {
            if frame.messageAcked <= 0 {
                continue;
            }
            let delta = frame.messageAcked.wrapping_sub(frame.messageSent);
            count += 1;
            total = total.wrapping_add(delta);
        }
        let ping = if count == 0 { 999 } else { (total / count).min(999) };
        sv.svs.clients[i].ping = ping;

        // let the game dll know about the ping
        sv.edit_game_client(i as c_int, |ps| ps.ping = ping);
    }
}

/// If a packet has not been received from a client for timeout->integer
/// seconds, drop the conneciton.  Server time is used instead of
/// realtime to avoid dropping the local client while debugging.
///
/// When a client is normally dropped, the client_t goes into a zombie state
/// for a few seconds to make sure any final reliable message gets resent
/// if necessary
pub(crate) fn SV_CheckTimeouts(sv: &mut ServerState) -> ComResult<()> {
    let time = sv.svs.time;
    let droppoint = time.wrapping_sub(1000i32.wrapping_mul(sv_timeout.get().integer()));
    let zombiepoint = time.wrapping_sub(1000i32.wrapping_mul(sv_zombietime.get().integer()));

    for i in 0..maxclients().min(sv.svs.clients.len()) {
        let time = sv.svs.time;
        let c = &mut sv.svs.clients[i];
        // message times may be wrong across a changelevel
        if c.lastPacketTime > time {
            c.lastPacketTime = time;
        }

        if c.state == CS_ZOMBIE && c.lastPacketTime < zombiepoint {
            // using the client id cause the cl->name is empty at this point
            com_dprintf!(c"Going from CS_ZOMBIE to CS_FREE for client %d\n".as_ptr(), i as c_int);
            c.state = CS_FREE; // can now be reused
            continue;
        }
        if c.state >= CS_CONNECTED && c.lastPacketTime < droppoint {
            // wait several frames so a debugger session doesn't
            // cause a timeout
            c.timeoutCount = c.timeoutCount.wrapping_add(1);
            if c.timeoutCount > 5 {
                SV_DropClient(sv, i, c"timed out")?;
                sv.svs.clients[i].state = CS_FREE; // don't bother with zombie state
            }
        } else {
            c.timeoutCount = 0;
        }
    }
    Ok(())
}

pub(crate) fn SV_CheckPaused(sv: &ServerState) -> ComResult<c_int> {
    if cl_paused.get().integer() == 0 {
        return Ok(0);
    }

    // only pause if there is just a single client connected
    let mut count = 0;
    for cl in sv.svs.clients.iter().take(maxclients()) {
        if cl.state >= CS_CONNECTED && cl.netchan.remoteAddress.type_ != NA_BOT {
            count += 1;
        }
    }

    if count > 1 {
        // don't pause
        if sv_paused.get().integer() != 0 {
            Cvar_Set(c"sv_paused", c"0")?;
        }
        return Ok(0);
    }

    if sv_paused.get().integer() == 0 {
        Cvar_Set(c"sv_paused", c"1")?;
    }
    Ok(1)
}

/// Player movement occurs as a result of packet events, which
/// happen before SV_Frame is called
pub fn SV_Frame(sv: &mut ServerState, msec: c_int) -> ComResult<()> {
    // the menu kills the server with this cvar
    if sv_killserver.get().integer() != 0 {
        SV_Shutdown(sv, Some(c"Server was killed.\n"))?;
        Cvar_Set(c"sv_killserver", c"0")?;
        return Ok(());
    }

    if com_sv_running.get().integer() == 0 {
        return Ok(());
    }

    // allow pause if only the local client is connected
    if SV_CheckPaused(sv)? != 0 {
        return Ok(());
    }

    // if it isn't time for the next frame, do nothing
    if sv_fps.get().integer() < 1 {
        Cvar_Set(c"sv_fps", c"10")?;
    }
    let frameMsec = 1000 / sv_fps.get().integer();

    sv.sv.timeResidual = sv.sv.timeResidual.wrapping_add(msec);

    if com_dedicated.get().integer() == 0 {
        SV_BotFrame(sv, sv.svs.time.wrapping_add(sv.sv.timeResidual))?;
    }

    if com_dedicated.get().integer() != 0 && sv.sv.timeResidual < frameMsec {
        // NET_Sleep will give the OS time slices until either get a packet
        // or time enough for a server frame has gone by
        NET_Sleep(frameMsec - sv.sv.timeResidual);
        return Ok(());
    }

    // if time is about to hit the 32nd bit, kick all clients
    // and clear sv.time, rather
    // than checking for negative time wraparound everywhere.
    // 2giga-milliseconds = 23 days, so it won't be too often
    if sv.svs.time > 0x70000000 {
        SV_Shutdown(sv, Some(c"Restarting server due to time wrapping"))?;
        Cbuf_AddText(c"vstr nextmap\n");
        return Ok(());
    }
    // this can happen considerably earlier when lots of clients play and the map doesn't change
    if sv.svs.nextSnapshotEntities >= 0x7FFFFFFE_i32.wrapping_sub(sv.svs.numSnapshotEntities()) {
        SV_Shutdown(sv, Some(c"Restarting server due to numSnapshotEntities wrapping"))?;
        Cbuf_AddText(c"vstr nextmap\n");
        return Ok(());
    }

    if sv.sv.restartTime != 0 && sv.svs.time >= sv.sv.restartTime {
        sv.sv.restartTime = 0;
        Cbuf_AddText(c"map_restart 0\n");
        return Ok(());
    }

    // update infostrings if anything has been changed
    if cvar_modifiedFlags.load(Relaxed) & CVAR_SERVERINFO != 0 {
        SV_SetConfigstring(sv, CS_SERVERINFO, &Cvar_InfoString(CVAR_SERVERINFO))?;
        cvar_modifiedFlags.fetch_and(!CVAR_SERVERINFO, Relaxed);
    }
    if cvar_modifiedFlags.load(Relaxed) & CVAR_SYSTEMINFO != 0 {
        SV_SetConfigstring(sv, CS_SYSTEMINFO, &Cvar_InfoString_Big(CVAR_SYSTEMINFO))?;
        cvar_modifiedFlags.fetch_and(!CVAR_SYSTEMINFO, Relaxed);
    }

    let startTime = if com_speeds.get().integer() != 0 {
        Sys_Milliseconds()
    } else {
        0 // quite a compiler warning
    };

    // update ping based on the all received frames
    SV_CalcPings(sv);

    if com_dedicated.get().integer() != 0 {
        SV_BotFrame(sv, sv.svs.time)?;
    }

    // run the game simulation in chunks
    while sv.sv.timeResidual >= frameMsec {
        sv.sv.timeResidual -= frameMsec;
        sv.svs.time = sv.svs.time.wrapping_add(frameMsec);

        // let everything in the world think and move
        game_run_frame(sv, sv.svs.time)?;
    }

    if com_speeds.get().integer() != 0 {
        time_game.store(Sys_Milliseconds().wrapping_sub(startTime), Relaxed);
    }

    // check timeouts
    SV_CheckTimeouts(sv)?;

    // send messages back to the clients
    SV_SendClientMessages(sv)?;

    // send a heartbeat to the master if needed
    SV_MasterHeartbeat(sv)?;
    Ok(())
}
