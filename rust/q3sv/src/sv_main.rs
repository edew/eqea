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
//! `SVC_RemoteCommand`'s `lasttime` is a function static, as in the C:
//! [`SVC_RemoteCommand_lasttime`] (public for the tests).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};
use std::ptr::{addr_of_mut, null_mut};

use q3shared::c;
use q3shared::cvar::CvarCell;
use q3shared::libc::{strcmp, strcpy, strlen, strncmp, strstr};
use q3shared::q_shared::{Info_SetValueForKey, Info_ValueForKey, Q_stricmp, Q_strcat, Q_strncmp, Q_strncpyz, ShortSwap};
use qcommon::cmd::{Cbuf_AddText, Cmd_Argv, Cmd_Cmd, Cmd_ExecuteString, Cmd_TokenizeString};
use qcommon::common::{cl_paused, com_dedicated, com_speeds, com_sv_running, sv_paused, time_game, Com_BeginRedirect, Com_EndRedirect, Com_Milliseconds};
use qcommon::cvar::{cvar_modifiedFlags, Cvar_InfoString, Cvar_InfoString_Big, Cvar_Set, Cvar_VariableString, Cvar_VariableValue};
use qcommon::huffman::Huff_Decompress;
use qcommon::msg::{MSG_BeginReadingOOB, MSG_ReadLong, MSG_ReadShort, MSG_ReadStringLine};
use qcommon::net_chan::{NET_AdrToString, NET_CompareBaseAdr, NET_StringToAdr, NA_BOT, NS_SERVER};
use qcommon::vm::vm_call;

use crate::engine::{Sys_Milliseconds, NET_Sleep};
use crate::sv_bot::SV_BotFrame;
use crate::sv_client::{SV_AuthorizeIpPacket, SV_DirectConnect, SV_DropClient, SV_ExecuteClientMessage, SV_GetChallenge};
use crate::sv_game::SV_GameClientNum;
use crate::sv_init::{SV_SetConfigstring, SV_Shutdown};
use crate::sv_net_chan::SV_Netchan_Process;
use crate::sv_snapshot::SV_SendClientMessages;
use q3types::*;

pub static mut svs: serverStatic_t = unsafe { std::mem::zeroed() }; // persistant server info
pub static mut sv: server_t = unsafe { std::mem::zeroed() }; // local server
pub static mut gvm: *mut qcommon::vm::Vm = null_mut(); // game virtual machine // bk001212 init

pub(crate) static sv_fps: CvarCell = CvarCell::new(); // time rate for running non-clients
pub(crate) static sv_timeout: CvarCell = CvarCell::new(); // seconds without any message
pub(crate) static sv_zombietime: CvarCell = CvarCell::new(); // seconds to sink messages after disconnect
pub(crate) static sv_rconPassword: CvarCell = CvarCell::new(); // password for remote server commands
pub(crate) static sv_privatePassword: CvarCell = CvarCell::new(); // password for the privateClient slots
pub(crate) static sv_allowDownload: CvarCell = CvarCell::new();
pub static sv_maxclients: CvarCell = CvarCell::new();

pub(crate) static sv_privateClients: CvarCell = CvarCell::new(); // number of clients reserved for password
pub(crate) static sv_hostname: CvarCell = CvarCell::new();
pub(crate) static sv_master: [CvarCell; MAX_MASTER_SERVERS as usize] = [const { CvarCell::new() }; MAX_MASTER_SERVERS as usize]; // master server ip address
pub(crate) static sv_reconnectlimit: CvarCell = CvarCell::new(); // minimum seconds between connect messages
pub(crate) static sv_showloss: CvarCell = CvarCell::new(); // report when usercmds are lost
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

/*
=============================================================================

EVENT MESSAGES

=============================================================================
*/

static mut expand_string: [c_char; 1024] = [0; 1024];

/// Converts newlines to "\n" so a line prints nicer
pub unsafe fn SV_ExpandNewlines(mut in_: *mut c_char) -> *mut c_char {
    let string = addr_of_mut!(expand_string) as *mut c_char;
    let mut l: usize = 0;
    while *in_ != 0 && l < 1024 - 3 {
        if *in_ == b'\n' as c_char {
            *string.add(l) = b'\\' as c_char;
            l += 1;
            *string.add(l) = b'n' as c_char;
            l += 1;
        } else {
            *string.add(l) = *in_;
            l += 1;
        }
        in_ = in_.add(1);
    }
    *string.add(l) = 0;

    string
}

/// The given command will be transmitted to the client, and is guaranteed to
/// not have future snapshot_t executed before it is executed
pub(crate) unsafe fn SV_AddServerCommand(client: *mut client_t, cmd: *const c_char) {
    // this is very ugly but it's also a waste to for instance send multiple config string updates
    // for the same config string index in one snapshot
    //	if ( SV_ReplacePendingServerCommands( client, cmd ) ) {
    //		return;
    //	}

    (*client).reliableSequence = (*client).reliableSequence.wrapping_add(1);
    // if we would be losing an old command that hasn't been acknowledged,
    // we must drop the connection
    // we check == instead of >= so a broadcast print added by SV_DropClient()
    // doesn't cause a recursive drop client
    if (*client).reliableSequence.wrapping_sub((*client).reliableAcknowledge) == MAX_RELIABLE_COMMANDS + 1 {
        com_printf!(c!("===== pending server commands =====\n"));
        let mut i = (*client).reliableAcknowledge.wrapping_add(1);
        while i <= (*client).reliableSequence {
            com_printf!(
                c!("cmd %5d: %s\n"),
                i,
                (*client).reliableCommands[(i & (MAX_RELIABLE_COMMANDS - 1)) as usize].as_ptr(),
            );
            i = i.wrapping_add(1);
        }
        com_printf!(c!("cmd %5d: %s\n"), i, cmd);
        SV_DropClient(client, c!("Server command overflow"));
        return;
    }
    let index = ((*client).reliableSequence & (MAX_RELIABLE_COMMANDS - 1)) as usize;
    Q_strncpyz((*client).reliableCommands[index].as_mut_ptr(), cmd, MAX_STRING_CHARS);
}

/// Sends a reliable command string to be interpreted by
/// the client game module: "cp", "print", "chat", etc
/// A NULL client will broadcast to all clients
///
/// This is the C's function after its `vsnprintf`: `SV_SendServerCommand!`
/// (lib.rs) formats the command and calls it.
pub(crate) unsafe fn sv_send_server_command(cl: *mut client_t, message: *mut c_char) {
    if !cl.is_null() {
        SV_AddServerCommand(cl, message);
        return;
    }

    // hack to echo broadcast prints to console
    if com_dedicated.get().integer() != 0 && strncmp(message, c!("print"), 5) == 0 {
        com_printf!(c!("broadcast: %s\n"), SV_ExpandNewlines(message));
    }

    // send the data to all relevent clients
    let mut client = svs.clients;
    for _j in 0..sv_maxclients.get().integer() {
        if (*client).state >= CS_PRIMED {
            SV_AddServerCommand(client, message);
        }
        client = client.add(1);
    }
}

/*
==============================================================================

MASTER SERVER FUNCTIONS

==============================================================================
*/

pub(crate) const HEARTBEAT_MSEC: c_int = 300 * 1000;
pub(crate) const HEARTBEAT_GAME: *const c_char = c!("QuakeArena-1");

/// SV_MasterHeartbeat's `static netadr_t adr[MAX_MASTER_SERVERS]`.
pub(crate) static mut SV_MasterHeartbeat_adr: [netadr_t; MAX_MASTER_SERVERS as usize] = unsafe { std::mem::zeroed() };

/// Send a message to the masters every few minutes to
/// let it know we are alive, and log information.
/// We will also have a heartbeat sent when a server
/// changes from empty to non-empty, and full to non-full,
/// but not on every player enter or exit.
pub(crate) unsafe fn SV_MasterHeartbeat() {
    let adr = addr_of_mut!(SV_MasterHeartbeat_adr) as *mut netadr_t;

    // "dedicated 1" is for lan play, "dedicated 2" is for inet public play
    if com_dedicated.try_get().is_none() || com_dedicated.get().integer() != 2 {
        return; // only dedicated servers send heartbeats
    }

    // if not time yet, don't send anything
    if svs.time < svs.nextHeartbeatTime {
        return;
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

            com_printf!(c!("Resolving %s\n"), m.string_ptr());
            if NET_StringToAdr(m.string_ptr(), adr.add(i)) == 0 {
                // if the address failed to resolve, clear it
                // so we don't take repeated dns hits
                com_printf!(c!("Couldn't resolve address: %s\n"), m.string_ptr());
                Cvar_Set(m.name().as_ptr(), c!(""));
                m.set_modified(false);
                continue;
            }
            if strstr(c!(":"), m.string_ptr()).is_null() {
                (*adr.add(i)).port = ShortSwap(PORT_MASTER as i16) as u16;
            }
            let a = &*adr.add(i);
            com_printf!(
                c!("%s resolved to %i.%i.%i.%i:%i\n"),
                m.string_ptr(),
                a.ip[0] as c_int,
                a.ip[1] as c_int,
                a.ip[2] as c_int,
                a.ip[3] as c_int,
                ShortSwap(a.port as i16) as c_int,
            );
        }

        com_printf!(c!("Sending heartbeat to %s\n"), m.string_ptr());
        // this command should be changed if the server info / status format
        // ever incompatably changes
        net_out_of_band_print!(NS_SERVER, *adr.add(i), c!("heartbeat %s\n"), HEARTBEAT_GAME);
    }
}

/// Informs all masters that this server is going down
pub(crate) unsafe fn SV_MasterShutdown() {
    // send a hearbeat right now
    svs.nextHeartbeatTime = -9999;
    SV_MasterHeartbeat();

    // send it again to minimize chance of drops
    svs.nextHeartbeatTime = -9999;
    SV_MasterHeartbeat();

    // when the master tries to poll the server, it won't respond, so
    // it will be removed from the list
}

/*
==============================================================================

CONNECTIONLESS COMMANDS

==============================================================================
*/

/// Responds with all the info that qplug or qspy can see about the server
/// and all connected players.  Used for getting detailed information after
/// the simple info query.
pub(crate) unsafe fn SVC_Status(from: netadr_t) {
    let mut player = [0 as c_char; 1024];
    let mut status = [0 as c_char; MAX_MSGLEN as usize];
    let mut infostring = [0 as c_char; MAX_INFO_STRING as usize];

    // ignore if we are in single player
    if Cvar_VariableValue(c!("g_gametype")) == GT_SINGLE_PLAYER as f32 {
        return;
    }

    strcpy(infostring.as_mut_ptr(), Cvar_InfoString(CVAR_SERVERINFO));

    // echo back the parameter to status. so master servers can use it as a challenge
    // to prevent timed spoofed reply packets that add ghost servers
    Info_SetValueForKey(infostring.as_mut_ptr(), c!("challenge"), Cmd_Argv(1));

    // add "demo" to the sv_keywords if restricted
    if Cvar_VariableValue(c!("fs_restrict")) != 0.0 {
        let mut keywords = [0 as c_char; MAX_INFO_STRING as usize];

        com_sprintf!(
            keywords.as_mut_ptr(),
            keywords.len() as c_int,
            c!("demo %s"),
            Info_ValueForKey(infostring.as_ptr(), c!("sv_keywords")),
        );
        Info_SetValueForKey(infostring.as_mut_ptr(), c!("sv_keywords"), keywords.as_ptr());
    }

    status[0] = 0;
    let mut statusLength: c_int = 0;

    for i in 0..sv_maxclients.get().integer() {
        let cl = &*svs.clients.offset(i as isize);
        if cl.state >= CS_CONNECTED {
            let ps = SV_GameClientNum(i);
            com_sprintf!(
                player.as_mut_ptr(),
                player.len() as c_int,
                c!("%i %i \"%s\"\n"),
                (*ps).persistant[PERS_SCORE as usize],
                cl.ping,
                cl.name.as_ptr(),
            );
            let playerLength = strlen(player.as_ptr()) as c_int;
            if (statusLength + playerLength) as usize >= status.len() {
                break; // can't hold any more
            }
            strcpy(status.as_mut_ptr().offset(statusLength as isize), player.as_ptr());
            statusLength += playerLength;
        }
    }

    net_out_of_band_print!(NS_SERVER, from, c!("statusResponse\n%s\n%s"), infostring.as_ptr(), status.as_ptr());
}

/// Responds with a short info message that should be enough to determine
/// if a user is interested in a server to do a full status
pub(crate) unsafe fn SVC_Info(from: netadr_t) {
    let mut infostring = [0 as c_char; MAX_INFO_STRING as usize];

    // ignore if we are in single player
    if Cvar_VariableValue(c!("g_gametype")) == GT_SINGLE_PLAYER as f32
        || Cvar_VariableValue(c!("ui_singlePlayerActive")) != 0.0
    {
        return;
    }

    // don't count privateclients
    let mut count: c_int = 0;
    let mut i = sv_privateClients.get().integer();
    while i < sv_maxclients.get().integer() {
        if (*svs.clients.offset(i as isize)).state >= CS_CONNECTED {
            count += 1;
        }
        i += 1;
    }

    infostring[0] = 0;
    let s = infostring.as_mut_ptr();

    // echo back the parameter to status. so servers can use it as a challenge
    // to prevent timed spoofed reply packets that add ghost servers
    Info_SetValueForKey(s, c!("challenge"), Cmd_Argv(1));

    Info_SetValueForKey(s, c!("protocol"), va!(c!("%i"), PROTOCOL_VERSION));
    Info_SetValueForKey(s, c!("hostname"), sv_hostname.get().string_ptr());
    Info_SetValueForKey(s, c!("mapname"), sv_mapname.get().string_ptr());
    Info_SetValueForKey(s, c!("clients"), va!(c!("%i"), count));
    Info_SetValueForKey(
        s,
        c!("sv_maxclients"),
        va!(c!("%i"), sv_maxclients.get().integer().wrapping_sub(sv_privateClients.get().integer())),
    );
    Info_SetValueForKey(s, c!("gametype"), va!(c!("%i"), sv_gametype.get().integer()));
    Info_SetValueForKey(s, c!("pure"), va!(c!("%i"), sv_pure.get().integer()));

    if sv_minPing.get().integer() != 0 {
        Info_SetValueForKey(s, c!("minPing"), va!(c!("%i"), sv_minPing.get().integer()));
    }
    if sv_maxPing.get().integer() != 0 {
        Info_SetValueForKey(s, c!("maxPing"), va!(c!("%i"), sv_maxPing.get().integer()));
    }
    let gamedir = Cvar_VariableString(c!("fs_game"));
    if *gamedir != 0 {
        Info_SetValueForKey(s, c!("game"), gamedir);
    }

    net_out_of_band_print!(NS_SERVER, from, c!("infoResponse\n%s"), s);
}

pub(crate) unsafe extern "C" fn SV_FlushRedirect(outputbuf: *mut c_char) {
    net_out_of_band_print!(NS_SERVER, svs.redirectAddress, c!("print\n%s"), outputbuf);
}

/// SVC_RemoteCommand's `static unsigned int lasttime`.
pub(crate) static mut SVC_RemoteCommand_lasttime: u32 = 0;

// TTimo - scaled down to accumulate, but not overflow anything network wise, print wise etc.
// (OOB messages are the bottleneck here)
pub(crate) const SV_OUTPUTBUF_LENGTH: usize = 1024 - 16;

/// The redirect buffer: a local in the C, live only for the call.
static mut sv_outputbuf: [c_char; SV_OUTPUTBUF_LENGTH] = [0; SV_OUTPUTBUF_LENGTH];

/// An rcon packet arrived from the network.
/// Shift down the remaining args
/// Redirect all printfs
pub(crate) unsafe fn SVC_RemoteCommand(from: netadr_t, _msg: &mut msg_t) {
    let valid: bool;
    let mut remaining = [0 as c_char; 1024];

    // TTimo - https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=534
    let time = Com_Milliseconds() as u32;
    if time < SVC_RemoteCommand_lasttime.wrapping_add(500) {
        return;
    }
    SVC_RemoteCommand_lasttime = time;

    if sv_rconPassword.get().string_eq(c"") || strcmp(Cmd_Argv(1), sv_rconPassword.get().string_ptr()) != 0 {
        valid = false;
        com_printf!(c!("Bad rcon from %s:\n%s\n"), NET_AdrToString(from), Cmd_Argv(2));
    } else {
        valid = true;
        com_printf!(c!("Rcon from %s:\n%s\n"), NET_AdrToString(from), Cmd_Argv(2));
    }

    // start redirecting all print outputs to the packet
    svs.redirectAddress = from;
    Com_BeginRedirect(addr_of_mut!(sv_outputbuf) as *mut c_char, SV_OUTPUTBUF_LENGTH as c_int, Some(SV_FlushRedirect));

    if sv_rconPassword.get().string_eq(c"") {
        com_printf!(c!("No rconpassword set on the server.\n"));
    } else if !valid {
        com_printf!(c!("Bad rconpassword.\n"));
    } else {
        remaining[0] = 0;

        // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=543
        // get the command directly, "rcon <pass> <command>" to avoid quoting issues
        // extract the command by walking
        // since the cmd formatting can fuckup (amount of spaces), using a dumb step by step parsing
        let mut cmd_aux = Cmd_Cmd();
        cmd_aux = cmd_aux.add(4);
        while *cmd_aux == b' ' as c_char {
            cmd_aux = cmd_aux.add(1);
        }
        while *cmd_aux != 0 && *cmd_aux != b' ' as c_char {
            // password
            cmd_aux = cmd_aux.add(1);
        }
        while *cmd_aux == b' ' as c_char {
            cmd_aux = cmd_aux.add(1);
        }

        Q_strcat(remaining.as_mut_ptr(), remaining.len() as c_int, cmd_aux);

        Cmd_ExecuteString(remaining.as_ptr());
    }

    Com_EndRedirect();
}

/// A connectionless packet has four leading 0xff
/// characters to distinguish it from a game channel.
/// Clients that are in the game can still send
/// connectionless packets.
pub(crate) unsafe fn SV_ConnectionlessPacket(from: netadr_t, msg: &mut msg_t) {
    MSG_BeginReadingOOB(msg);
    MSG_ReadLong(msg); // skip the -1 marker

    if Q_strncmp(c!("connect"), (*msg).data.add(4) as *const c_char, 7) == 0 {
        Huff_Decompress(msg, 12);
    }

    let s = MSG_ReadStringLine(msg);
    Cmd_TokenizeString(s);

    let c = Cmd_Argv(0);
    com_dprintf!(c!("SV packet %s : %s\n"), NET_AdrToString(from), c);

    if Q_stricmp(c, c!("getstatus")) == 0 {
        SVC_Status(from);
    } else if Q_stricmp(c, c!("getinfo")) == 0 {
        SVC_Info(from);
    } else if Q_stricmp(c, c!("getchallenge")) == 0 {
        SV_GetChallenge(from);
    } else if Q_stricmp(c, c!("connect")) == 0 {
        SV_DirectConnect(from);
    } else if Q_stricmp(c, c!("ipAuthorize")) == 0 {
        SV_AuthorizeIpPacket(from);
    } else if Q_stricmp(c, c!("rcon")) == 0 {
        SVC_RemoteCommand(from, msg);
    } else if Q_stricmp(c, c!("disconnect")) == 0 {
        // if a client starts up a local server, we may see some spurious
        // server disconnect messages when their new server sees our final
        // sequenced messages to the old client
    } else {
        com_dprintf!(c!("bad connectionless packet from %s:\n%s\n"), NET_AdrToString(from), s);
    }
}

//============================================================================

pub unsafe extern "C" fn SV_PacketEvent(from: netadr_t, msg: *mut msg_t) {
    let msg = &mut *msg;
    // check for connectionless packet (0xffffffff) first
    if (*msg).cursize >= 4 && ((*msg).data as *const c_int).read_unaligned() == -1 {
        SV_ConnectionlessPacket(from, msg);
        return;
    }

    // read the qport out of the message so we can fix up
    // stupid address translating routers
    MSG_BeginReadingOOB(msg);
    MSG_ReadLong(msg); // sequence number
    let qport = MSG_ReadShort(msg) & 0xffff;

    // find which client the message is from
    let mut cl = svs.clients;
    for _i in 0..sv_maxclients.get().integer() {
        let c = &mut *cl;
        cl = cl.add(1);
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
            com_printf!(c!("SV_PacketEvent: fixing up a translated port\n"));
            c.netchan.remoteAddress.port = from.port;
        }

        // make sure it is a valid, in sequence packet
        if SV_Netchan_Process(c, msg) != 0 {
            // zombie clients still need to do the Netchan_Process
            // to make sure they don't need to retransmit the final
            // reliable message, but they don't do any other processing
            if c.state != CS_ZOMBIE {
                c.lastPacketTime = svs.time; // don't timeout
                SV_ExecuteClientMessage(c, msg);
            }
        }
        return;
    }

    // if we received a sequenced packet from an address we don't recognize,
    // send an out of band disconnect packet to it
    net_out_of_band_print!(NS_SERVER, from, c!("disconnect"));
}

/// Updates the cl->ping variables
pub(crate) unsafe fn SV_CalcPings() {
    for i in 0..sv_maxclients.get().integer() {
        let cl = &mut *svs.clients.offset(i as isize);
        if cl.state != CS_ACTIVE {
            cl.ping = 999;
            continue;
        }
        if cl.gentity.is_null() {
            cl.ping = 999;
            continue;
        }
        if (*cl.gentity).r.svFlags & SVF_BOT != 0 {
            cl.ping = 0;
            continue;
        }

        let mut total: c_int = 0;
        let mut count: c_int = 0;
        for j in 0..PACKET_BACKUP as usize {
            if cl.frames[j].messageAcked <= 0 {
                continue;
            }
            let delta = cl.frames[j].messageAcked.wrapping_sub(cl.frames[j].messageSent);
            count += 1;
            total = total.wrapping_add(delta);
        }
        if count == 0 {
            cl.ping = 999;
        } else {
            cl.ping = total / count;
            if cl.ping > 999 {
                cl.ping = 999;
            }
        }

        // let the game dll know about the ping
        let ps = SV_GameClientNum(i);
        (*ps).ping = cl.ping;
    }
}

/// If a packet has not been received from a client for timeout->integer
/// seconds, drop the conneciton.  Server time is used instead of
/// realtime to avoid dropping the local client while debugging.
///
/// When a client is normally dropped, the client_t goes into a zombie state
/// for a few seconds to make sure any final reliable message gets resent
/// if necessary
pub(crate) unsafe fn SV_CheckTimeouts() {
    let droppoint = svs.time.wrapping_sub(1000i32.wrapping_mul(sv_timeout.get().integer()));
    let zombiepoint = svs.time.wrapping_sub(1000i32.wrapping_mul(sv_zombietime.get().integer()));

    let mut cl = svs.clients;
    for i in 0..sv_maxclients.get().integer() {
        let c = &mut *cl;
        cl = cl.add(1);
        // message times may be wrong across a changelevel
        if c.lastPacketTime > svs.time {
            c.lastPacketTime = svs.time;
        }

        if c.state == CS_ZOMBIE && c.lastPacketTime < zombiepoint {
            // using the client id cause the cl->name is empty at this point
            com_dprintf!(c!("Going from CS_ZOMBIE to CS_FREE for client %d\n"), i);
            c.state = CS_FREE; // can now be reused
            continue;
        }
        if c.state >= CS_CONNECTED && c.lastPacketTime < droppoint {
            // wait several frames so a debugger session doesn't
            // cause a timeout
            c.timeoutCount = c.timeoutCount.wrapping_add(1);
            if c.timeoutCount > 5 {
                SV_DropClient(c, c!("timed out"));
                c.state = CS_FREE; // don't bother with zombie state
            }
        } else {
            c.timeoutCount = 0;
        }
    }
}

pub(crate) unsafe fn SV_CheckPaused() -> c_int {
    if cl_paused.get().integer() == 0 {
        return 0;
    }

    // only pause if there is just a single client connected
    let mut count = 0;
    let mut cl = svs.clients;
    for _i in 0..sv_maxclients.get().integer() {
        if (*cl).state >= CS_CONNECTED && (*cl).netchan.remoteAddress.type_ != NA_BOT {
            count += 1;
        }
        cl = cl.add(1);
    }

    if count > 1 {
        // don't pause
        if sv_paused.get().integer() != 0 {
            Cvar_Set(c!("sv_paused"), c!("0"));
        }
        return 0;
    }

    if sv_paused.get().integer() == 0 {
        Cvar_Set(c!("sv_paused"), c!("1"));
    }
    1
}

/// Player movement occurs as a result of packet events, which
/// happen before SV_Frame is called
pub unsafe extern "C" fn SV_Frame(msec: c_int) {
    // the menu kills the server with this cvar
    if sv_killserver.get().integer() != 0 {
        SV_Shutdown(c!("Server was killed.\n") as *mut c_char);
        Cvar_Set(c!("sv_killserver"), c!("0"));
        return;
    }

    if com_sv_running.get().integer() == 0 {
        return;
    }

    // allow pause if only the local client is connected
    if SV_CheckPaused() != 0 {
        return;
    }

    // if it isn't time for the next frame, do nothing
    if sv_fps.get().integer() < 1 {
        Cvar_Set(c!("sv_fps"), c!("10"));
    }
    let frameMsec = 1000 / sv_fps.get().integer();

    sv.timeResidual = sv.timeResidual.wrapping_add(msec);

    if com_dedicated.get().integer() == 0 {
        SV_BotFrame(svs.time.wrapping_add(sv.timeResidual));
    }

    if com_dedicated.get().integer() != 0 && sv.timeResidual < frameMsec {
        // NET_Sleep will give the OS time slices until either get a packet
        // or time enough for a server frame has gone by
        NET_Sleep(frameMsec - sv.timeResidual);
        return;
    }

    // if time is about to hit the 32nd bit, kick all clients
    // and clear sv.time, rather
    // than checking for negative time wraparound everywhere.
    // 2giga-milliseconds = 23 days, so it won't be too often
    if svs.time > 0x70000000 {
        SV_Shutdown(c!("Restarting server due to time wrapping") as *mut c_char);
        Cbuf_AddText(c!("vstr nextmap\n"));
        return;
    }
    // this can happen considerably earlier when lots of clients play and the map doesn't change
    if svs.nextSnapshotEntities >= 0x7FFFFFFE_i32.wrapping_sub(svs.numSnapshotEntities) {
        SV_Shutdown(c!("Restarting server due to numSnapshotEntities wrapping") as *mut c_char);
        Cbuf_AddText(c!("vstr nextmap\n"));
        return;
    }

    if sv.restartTime != 0 && svs.time >= sv.restartTime {
        sv.restartTime = 0;
        Cbuf_AddText(c!("map_restart 0\n"));
        return;
    }

    // update infostrings if anything has been changed
    if cvar_modifiedFlags & CVAR_SERVERINFO != 0 {
        SV_SetConfigstring(CS_SERVERINFO, Cvar_InfoString(CVAR_SERVERINFO));
        cvar_modifiedFlags &= !CVAR_SERVERINFO;
    }
    if cvar_modifiedFlags & CVAR_SYSTEMINFO != 0 {
        SV_SetConfigstring(CS_SYSTEMINFO, Cvar_InfoString_Big(CVAR_SYSTEMINFO));
        cvar_modifiedFlags &= !CVAR_SYSTEMINFO;
    }

    let startTime = if com_speeds.get().integer() != 0 {
        Sys_Milliseconds()
    } else {
        0 // quite a compiler warning
    };

    // update ping based on the all received frames
    SV_CalcPings();

    if com_dedicated.get().integer() != 0 {
        SV_BotFrame(svs.time);
    }

    // run the game simulation in chunks
    while sv.timeResidual >= frameMsec {
        sv.timeResidual -= frameMsec;
        svs.time = svs.time.wrapping_add(frameMsec);

        // let everything in the world think and move
        vm_call(gvm, GAME_RUN_FRAME as c_int, &[svs.time]);
    }

    if com_speeds.get().integer() != 0 {
        time_game = Sys_Milliseconds().wrapping_sub(startTime);
    }

    // check timeouts
    SV_CheckTimeouts();

    // send messages back to the clients
    SV_SendClientMessages();

    // send a heartbeat to the master if needed
    SV_MasterHeartbeat();
}
