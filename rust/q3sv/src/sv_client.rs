//! sv_client.c: the server's side of a client: challenges and the
//! authorize server, connecting (`SV_DirectConnect`), dropping, the
//! gamestate, downloads, the client commands (`ucmds`), pure checks, the
//! userinfo, and parsing a client's packet (`SV_ExecuteClientMessage`).
//!
//! Undefined in the C, stopped at the bound here:
//! - `SV_DirectConnect`, after finding a free slot, resets
//!   `cl->reliableAcknowledge`/`reliableSequence` through the last loop's
//!   `cl`. That is the new slot, except when sv_privateClients >=
//!   sv_maxclients, a local client gives no private password and every
//!   slot is taken: then `cl` is one past the end of svs.clients. The
//!   write is skipped in that case (the slot it would have reset is wiped
//!   by `*newcl = temp` anyway).
//! - `SV_AuthorizeIpPacket` `sprintf`s the authorize server's reason into
//!   `char ret[1024]` (an argument can be longer) and then passes `ret` as
//!   the format of NET_OutOfBandPrint. Here the text is cut at 1023 bytes,
//!   and a `ret` with a `%` that is not `%%` (a conversion with no
//!   argument) is not sent.
//! - `SV_GetChallenge` `strcpy`s fs_game into `char game[1024]`: cut at
//!   1023 bytes here.
//! - The download window indexes `block % MAX_DOWNLOAD_WINDOW` with block
//!   counters that only count up from 0; were one to wrap negative the C
//!   would index before the arrays. `rem_euclid` here (the same for every
//!   value the C reaches).
//! - `((rand() << 16) ^ rand())` in SV_GetChallenge: see sv_init.rs (left
//!   call first, the shift wraps).
//!
//! A client is its slot number (`cl - svs.clients` in the C). Every
//! function takes the server's state, `sv`, from its caller (the entry
//! point entered it); the calls into the game (dropping, connecting, client
//! commands, moves) are sv_game's wrappers, which park it for the call, so
//! the slot is read afresh after each.
//!
//! The download block read in SV_WriteDownloadToClient is sent as far as
//! the block holds it (the C's `downloadBlockSize` after a failed read is
//! negative and was used as a length).
//!
//! `SV_ExecuteClientMessage` drops a client for an illegible message only
//! `#ifndef NDEBUG`: here when debug assertions are on (the CMake Release
//! build defines NDEBUG, the Debug build does not).
//!
//! SV_IsDownloadablePak is this fork's fix for CVE-2006-2082.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3core::cstr_raw::cstr;
use q3shared::com_err;
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, CStr, CString};

use q3shared::c;
use q3shared::libc::{c_atoi, c_rand};
use q3shared::q_shared::{Info_SetValueForKey, Info_ValueForKey, Q_stricmp, Q_strncpyz, ShortSwap};
use qcommon::cmd::{Cmd_Argc, Cmd_Argv, Cmd_TokenizeString};
use qcommon::common::{com_cl_running, com_dedicated, Com_HashKey};
use qcommon::cvar::{Cvar_Get, Cvar_Set, Cvar_VariableValue};
use qcommon::files::{
    FS_FCloseFile, FS_FileIsInPAK, FS_FilenameCompare, FS_LoadedPakPureChecksums, FS_Read, FS_ReferencedPakNames,
    FS_SV_FOpenFileRead, FS_idPak,
};
use qcommon::msg::{
    MSG_Bitstream, MSG_ReadByte, MSG_ReadDeltaUsercmdKey, MSG_ReadLong, MSG_ReadString, MSG_WriteBigString,
    MSG_WriteByte, MSG_WriteData, MSG_WriteDeltaEntity, MSG_WriteLong, MSG_WriteShort, MSG_WriteString,
};
use qcommon::net_chan::{
    NET_AdrToString, NET_CompareAdr, NET_CompareBaseAdr, NET_IsLocalAddress, NET_StringToAdr, Netchan_Setup, NA_BAD,
    NA_BOT, NS_SERVER,
};

use crate::engine::Sys_IsLANAddress;
use crate::state::{Client, ServerState, SvState};
use crate::sv_bot::SV_BotFreeClient;
use crate::sv_game::{
    game_client_begin, game_client_command, game_client_connect, game_client_disconnect, game_client_think,
    game_client_userinfo_changed,
};
use crate::sv_init::SV_SetUserinfo;
use crate::sv_main::*;
use crate::sv_snapshot::{SV_SendClientSnapshot, SV_SendMessageToClient, SV_UpdateServerCommandsToClient};
use q3types::*;

/// The download window slot of a block number (see the module doc).
#[inline]
fn win(block: c_int) -> usize {
    block.rem_euclid(MAX_DOWNLOAD_WINDOW) as usize
}

/// A "getchallenge" OOB command has been received
/// Returns a challenge number that can be used
/// in a subsequent connectResponse command.
/// We do this to prevent denial of service attacks that
/// flood the server with invalid connection IPs.  With a
/// challenge, they must give a valid IP address.
///
/// If we are authorizing, a challenge request will cause a packet
/// to be sent to the authorize server.
///
/// When an authorizeip is returned, a challenge response will be
/// sent to that ip.
pub(crate) fn SV_GetChallenge(sv: &mut ServerState, from: netadr_t) -> ComResult<()> {
    let svs = &mut sv.svs;
    // ignore if we are in single player
    if Cvar_VariableValue(c"g_gametype") == GT_SINGLE_PLAYER as f32
        || Cvar_VariableValue(c"ui_singlePlayerActive") != 0.0
    {
        return Ok(());
    }

    let mut oldest: c_int = 0;
    let mut oldestTime: c_int = 0x7fffffff;

    // see if we already have a challenge for this ip
    let mut i: c_int = 0;
    while i < MAX_CHALLENGES {
        let challenge = &svs.challenges[i as usize];
        if challenge.connected == 0 && NET_CompareAdr(from, challenge.adr) != 0 {
            break;
        }
        if challenge.time < oldestTime {
            oldestTime = challenge.time;
            oldest = i;
        }
        i += 1;
    }

    if i == MAX_CHALLENGES {
        // this is the first time this client has asked for a challenge
        let challenge = &mut svs.challenges[oldest as usize];

        let r1 = c_rand();
        let r2 = c_rand();
        challenge.challenge = ((r1 << 16) ^ r2) ^ svs.time;
        challenge.adr = from;
        challenge.firstTime = svs.time;
        challenge.time = svs.time;
        challenge.connected = 0;
        i = oldest;
    }
    let challenge = i as usize;

    // if they are on a lan address, send the challengeResponse immediately
    if Sys_IsLANAddress(from) != 0 {
        svs.challenges[challenge].pingTime = svs.time;
        net_out_of_band_print!(NS_SERVER, from, c!("challengeResponse %i"), svs.challenges[challenge].challenge);
        return Ok(());
    }

    // look up the authorize server's IP
    let authorizeName = CStr::from_bytes_until_nul(AUTHORIZE_SERVER_NAME).unwrap_or(c"");
    if svs.authorizeAddress.ip[0] == 0 && svs.authorizeAddress.type_ != NA_BAD {
        com_printf!(c!("Resolving %s\n"), authorizeName.as_ptr());
        match NET_StringToAdr(authorizeName) {
            Some(adr) => svs.authorizeAddress = adr,
            None => {
                // a failed lookup is NA_BAD
                svs.authorizeAddress.type_ = NA_BAD;
                com_printf!(c!("Couldn't resolve address\n"));
                return Ok(());
            }
        }
        svs.authorizeAddress.port = ShortSwap(PORT_AUTHORIZE as i16) as u16;
        com_printf!(
            c!("%s resolved to %i.%i.%i.%i:%i\n"),
            authorizeName.as_ptr(),
            svs.authorizeAddress.ip[0] as c_int,
            svs.authorizeAddress.ip[1] as c_int,
            svs.authorizeAddress.ip[2] as c_int,
            svs.authorizeAddress.ip[3] as c_int,
            ShortSwap(svs.authorizeAddress.port as i16) as c_int,
        );
    }

    // if they have been challenging for a long time and we
    // haven't heard anything from the authorize server, go ahead and
    // let them in, assuming the id server is down
    if svs.time.wrapping_sub(svs.challenges[challenge].firstTime) > AUTHORIZE_TIMEOUT {
        com_dprintf!(c!("authorize server timed out\n"));

        svs.challenges[challenge].pingTime = svs.time;
        net_out_of_band_print!(
            NS_SERVER,
            svs.challenges[challenge].adr,
            c!("challengeResponse %i"),
            svs.challenges[challenge].challenge
        );
        return Ok(());
    }

    // otherwise send their ip to the authorize server
    if svs.authorizeAddress.type_ != NA_BAD {
        let mut game = [0 as c_char; 1024];

        com_dprintf!(c!("sending getIpAuthorize for %s\n"), NET_AdrToString(from).as_ptr());

        Q_strncpyz(&mut game, CStr::from_bytes_until_nul(BASEGAME).unwrap_or(c""));
        let fs = Cvar_Get(c"fs_game", c"", CVAR_INIT | CVAR_SYSTEMINFO)?.string();
        if !fs.is_empty() {
            Q_strncpyz(&mut game, &fs);
        }

        // the 0 is for backwards compatibility with obsolete sv_allowanonymous flags
        // getIpAuthorize <challenge> <IP> <game> 0 <auth-flag>
        net_out_of_band_print!(
            NS_SERVER,
            svs.authorizeAddress,
            c!("getIpAuthorize %i %i.%i.%i.%i %s 0 %s"),
            svs.challenges[challenge].challenge,
            from.ip[0] as c_int,
            from.ip[1] as c_int,
            from.ip[2] as c_int,
            from.ip[3] as c_int,
            game.as_ptr(),
            sv_strictAuth.get().string().as_ptr(),
        );
    }
    Ok(())
}

/// NET_OutOfBandPrint(NS_SERVER, adr, ret) with `ret` as the format and no
/// arguments: sent unless it holds a conversion (see the module doc).
fn oob_print_as_format(adr: netadr_t, ret: &CStr) {
    let b = ret.to_bytes();
    let mut p = 0;
    while p < b.len() {
        if b[p] == b'%' {
            if b.get(p + 1) != Some(&b'%') {
                return;
            }
            p += 1;
        }
        p += 1;
    }
    net_out_of_band_print!(NS_SERVER, adr, ret.as_ptr());
}

/// "print\n<reason>\n", cut to the C's `char ret[1024]`
fn print_reason(reason: &CStr) -> CString {
    let mut text = b"print\n".to_vec();
    text.extend_from_slice(reason.to_bytes());
    text.push(b'\n');
    text.truncate(1023);
    CString::new(text).unwrap_or_default()
}

/// A packet has been returned from the authorize server.
/// If we have a challenge adr for that ip, send the
/// challengeResponse to it
pub(crate) fn SV_AuthorizeIpPacket(sv: &mut ServerState, from: netadr_t) {
    let svs = &mut sv.svs;

    if NET_CompareBaseAdr(from, svs.authorizeAddress) == 0 {
        com_printf!(c!("SV_AuthorizeIpPacket: not from authorize server\n"));
        return;
    }

    let challenge = c_atoi(&Cmd_Argv(1));

    let mut i = 0usize;
    while i < MAX_CHALLENGES as usize {
        if svs.challenges[i].challenge == challenge {
            break;
        }
        i += 1;
    }
    if i == MAX_CHALLENGES as usize {
        com_printf!(c!("SV_AuthorizeIpPacket: challenge not found\n"));
        return;
    }

    // send a packet back to the original client
    svs.challenges[i].pingTime = svs.time;
    let s = Cmd_Argv(2);
    let r = Cmd_Argv(3); // reason

    if Q_stricmp(&s, c"demo") == 0 {
        if Cvar_VariableValue(c"fs_restrict") != 0.0 {
            // a demo client connecting to a demo server
            net_out_of_band_print!(
                NS_SERVER,
                svs.challenges[i].adr,
                c!("challengeResponse %i"),
                svs.challenges[i].challenge
            );
            return;
        }
        // they are a demo client trying to connect to a real server
        net_out_of_band_print!(NS_SERVER, svs.challenges[i].adr, c!("print\nServer is not a demo server\n"));
        // clear the challenge record so it won't timeout and let them through
        svs.challenges[i] = challenge_t::default();
        return;
    }
    if Q_stricmp(&s, c"accept") == 0 {
        net_out_of_band_print!(
            NS_SERVER,
            svs.challenges[i].adr,
            c!("challengeResponse %i"),
            svs.challenges[i].challenge
        );
        return;
    }
    if Q_stricmp(&s, c"unknown") == 0 {
        oob_print_as_format(svs.challenges[i].adr, &print_reason(&r));
        // clear the challenge record so it won't timeout and let them through
        svs.challenges[i] = challenge_t::default();
        return;
    }

    // authorization failed
    oob_print_as_format(svs.challenges[i].adr, &print_reason(&r));

    // clear the challenge record so it won't timeout and let them through
    svs.challenges[i] = challenge_t::default();
}

/// A "connect" OOB command has been received
pub(crate) fn SV_DirectConnect(sv: &mut ServerState, from: netadr_t) -> ComResult<()> {
    let mut userinfo = [0 as c_char; MAX_INFO_STRING as usize];
    let mut i: c_int;
    let mut count: c_int;

    com_dprintf!(c!("SVC_DirectConnect ()\n"));

    Q_strncpyz(&mut userinfo, &Cmd_Argv(1));

    let version = c_atoi(&Info_ValueForKey(cstr(&userinfo), c"protocol"));
    if version != PROTOCOL_VERSION {
        net_out_of_band_print!(NS_SERVER, from, c!("print\nServer uses protocol version %i.\n"), PROTOCOL_VERSION);
        com_dprintf!(c!("    rejected connect from version %i\n"), version);
        return Ok(());
    }

    let challenge = c_atoi(&Info_ValueForKey(cstr(&userinfo), c"challenge"));
    let qport = c_atoi(&Info_ValueForKey(cstr(&userinfo), c"qport"));

    let svs = &mut sv.svs;
    let maxclients = sv_maxclients.get().integer();
    // the client from `from`: the same address (without the port) and the
    // same qport or port
    let same = |cl: &Client| {
        cl.state != CS_FREE
            && NET_CompareBaseAdr(from, cl.netchan.remoteAddress) != 0
            && (cl.netchan.qport == qport || from.port == cl.netchan.remoteAddress.port)
    };

    // quick reject
    for cl in svs.clients.iter().take(maxclients.max(0) as usize) {
        if same(cl) {
            if svs.time.wrapping_sub(cl.lastConnectTime) < sv_reconnectlimit.get().integer().wrapping_mul(1000) {
                com_dprintf!(c!("%s:reconnect rejected : too soon\n"), NET_AdrToString(from).as_ptr());
                return Ok(());
            }
            break;
        }
    }

    // see if the challenge is valid (LAN clients don't need to challenge)
    if NET_IsLocalAddress(from) == 0 {
        i = 0;
        while i < MAX_CHALLENGES {
            if NET_CompareAdr(from, svs.challenges[i as usize].adr) != 0
                && challenge == svs.challenges[i as usize].challenge
            {
                break; // good
            }
            i += 1;
        }
        if i == MAX_CHALLENGES {
            net_out_of_band_print!(NS_SERVER, from, c!("print\nNo or bad challenge for address.\n"));
            return Ok(());
        }
        let time = svs.time;
        let ch = &mut svs.challenges[i as usize];
        // force the IP key/value pair so the game can filter based on ip
        Info_SetValueForKey(&mut userinfo, c"ip", &NET_AdrToString(from));

        let ping = time.wrapping_sub(ch.pingTime);
        com_printf!(c!("Client %i connecting with %i challenge ping\n"), i, ping);
        ch.connected = 1;

        // never reject a LAN client based on ping
        if Sys_IsLANAddress(from) == 0 {
            if sv_minPing.get().value() != 0.0 && (ping as f32) < sv_minPing.get().value() {
                // don't let them keep trying until they get a big delay
                net_out_of_band_print!(NS_SERVER, from, c!("print\nServer is for high pings only\n"));
                com_dprintf!(c!("Client %i rejected on a too low ping\n"), i);
                // reset the address otherwise their ping will keep increasing
                // with each connect message and they'd eventually be able to connect
                ch.adr.port = 0;
                return Ok(());
            }
            if sv_maxPing.get().value() != 0.0 && (ping as f32) > sv_maxPing.get().value() {
                net_out_of_band_print!(NS_SERVER, from, c!("print\nServer is for low pings only\n"));
                com_dprintf!(c!("Client %i rejected on a too high ping\n"), i);
                return Ok(());
            }
        }
    } else {
        // force the "ip" info key to "localhost"
        Info_SetValueForKey(&mut userinfo, c"ip", c"localhost");
    }

    // if there is already a slot for this ip, reuse it
    let mut newcl = None;
    for (i, cl) in svs.clients.iter().enumerate().take(maxclients.max(0) as usize) {
        if same(cl) {
            com_printf!(c!("%s:reconnect\n"), NET_AdrToString(from).as_ptr());
            newcl = Some(i);

            // this doesn't work because it nukes the players userinfo

            //			// disconnect the client from the game first so any flags the
            //			// player might have are dropped
            //			VM_Call( gvm, GAME_CLIENT_DISCONNECT, newcl - svs.clients );
            //
            break; // goto gotnewcl
        }
    }

    let newcl = match newcl {
        Some(n) => n,
        None => {
            // find a client slot
            // if "sv_privateClients" is set > 0, then that number
            // of client slots will be reserved for connections that
            // have "password" set to the value of "sv_privatePassword"
            // Info requests will report the maxclients as if the private
            // slots didn't exist, to prevent people from trying to connect
            // to a full server.
            // This is to allow us to reserve a couple slots here on our
            // servers so we can play without having to kick people.

            // check for privateClient password
            let password = Info_ValueForKey(cstr(&userinfo), c"password");
            let startIndex = if password == sv_privatePassword.get().string() {
                0
            } else {
                // skip past the reserved slots
                sv_privateClients.get().integer()
            };

            let mut newcl = None;
            i = startIndex;
            while i < maxclients {
                if svs.clients[i as usize].state == CS_FREE {
                    newcl = Some(i as usize);
                    break;
                }
                i += 1;
            }

            match newcl {
                Some(n) => {
                    // we got a newcl, so reset the reliableSequence and reliableAcknowledge
                    // (the C does it through the loop's last cl: see the module doc)
                    let cl = &mut svs.clients[n];
                    cl.reliableAcknowledge = 0;
                    cl.reliableSequence = 0;
                    n
                }
                None if NET_IsLocalAddress(from) != 0 => {
                    count = 0;
                    i = startIndex;
                    while i < maxclients {
                        if svs.clients[i as usize].netchan.remoteAddress.type_ == NA_BOT {
                            count += 1;
                        }
                        i += 1;
                    }
                    // if they're all bots
                    if count >= maxclients.wrapping_sub(startIndex) {
                        let last = (maxclients - 1) as usize;
                        SV_DropClient(sv, last, c"only bots on server")?;
                        // the loop's last cl was this slot (or, with
                        // startIndex past the slots, one past the end)
                        if startIndex < maxclients {
                            let cl = &mut sv.svs.clients[last];
                            cl.reliableAcknowledge = 0;
                            cl.reliableSequence = 0;
                        }
                        last
                    } else {
                        return com_err!(ERR_FATAL as c_int, c!("server is full on local connect\n"));
                    }
                }
                None => {
                    net_out_of_band_print!(NS_SERVER, from, c!("print\nServer is full.\n"));
                    com_dprintf!(c!("Rejected a connection.\n"));
                    return Ok(());
                }
            }
        }
    };

    // gotnewcl:
    // build a new connection
    // accept the new client
    // this is the only place a client_t is ever initialized
    let clientNum = newcl as c_int;
    let cl = &mut sv.svs.clients[newcl];
    *cl = Client::default(); // *newcl = temp;
    cl.gentity = Some(newcl);

    // save the challenge
    cl.challenge = challenge;

    // save the address
    Netchan_Setup(NS_SERVER, &mut cl.netchan, from, qport);
    // init the netchan queue
    cl.netchan_queue_ready = true;

    // save the userinfo
    Q_strncpyz(&mut cl.userinfo, cstr(&userinfo));

    // get the game a chance to reject this connection or modify the userinfo
    let denied = game_client_connect(sv, clientNum, true, false)?; // firstTime = qtrue
    if let Some(denied) = &denied {
        // we can't just use VM_ArgPtr, because that is only valid inside a VM_Call
        net_out_of_band_print!(NS_SERVER, from, c!("print\n%s\n"), denied.as_ptr());
        com_dprintf!(c!("Game rejected a connection: %s.\n"), denied.as_ptr());
        return Ok(());
    }

    let time = sv.svs.time;
    let cl = &mut sv.svs.clients[newcl];
    SV_UserinfoChanged(cl);

    // send the connect packet to the client
    net_out_of_band_print!(NS_SERVER, from, c!("connectResponse"));

    com_dprintf!(c!("Going from CS_FREE to CS_CONNECTED for %s\n"), cl.name.as_ptr());

    cl.state = CS_CONNECTED;
    cl.nextSnapshotTime = time;
    cl.lastPacketTime = time;
    cl.lastConnectTime = time;

    // when we receive the first packet from the client, we will
    // notice that it is from a different serverid and that the
    // gamestate message was not just sent, forcing a retransmit
    cl.gamestateMessageNum = -1;

    // if this was the first client on the server, or the last client
    // the server can hold, send a heartbeat to the master.
    count = 0;
    for cl in sv.svs.clients.iter().take(maxclients.max(0) as usize) {
        if cl.state >= CS_CONNECTED {
            count += 1;
        }
    }
    if count == 1 || count == maxclients {
        SV_Heartbeat(sv);
    }
    Ok(())
}

/// SV_Heartbeat_f: the master gets a heartbeat at the next SV_MasterHeartbeat
/// (sv_ccmds.rs's command is this with the state entered)
fn SV_Heartbeat(sv: &mut ServerState) {
    sv.svs.nextHeartbeatTime = -9999999;
}

/// Called when the player is totally leaving the server, either willingly
/// or unwillingly.  This is NOT called if the entire server is quiting
/// or crashing -- SV_FinalMessage() will handle that
pub(crate) fn SV_DropClient(sv: &mut ServerState, drop: usize, reason: &CStr) -> ComResult<()> {
    if sv.svs.clients[drop].state == CS_ZOMBIE {
        return Ok(()); // already dropped
    }

    let isBot = sv.svs.clients[drop].gentity.is_some_and(|n| sv.gentity(n as c_int).r.svFlags & SVF_BOT != 0);
    if !isBot {
        // see if we already have a challenge for this ip
        let adr = sv.svs.clients[drop].netchan.remoteAddress;
        for challenge in sv.svs.challenges.iter_mut() {
            if NET_CompareAdr(adr, challenge.adr) != 0 {
                challenge.connected = 0;
                break;
            }
        }
    }

    // Kill any download
    SV_CloseDownload(&mut sv.svs.clients[drop])?;

    // tell everyone why they got dropped
    SV_SendServerCommand!(sv, None, c"print \"%s^7 %s\n\"", sv.svs.clients[drop].name.as_ptr(), reason.as_ptr())?;

    let cl = &mut sv.svs.clients[drop];
    com_dprintf!(c!("Going to CS_ZOMBIE for %s\n"), cl.name.as_ptr());
    cl.state = CS_ZOMBIE; // become free in a few seconds

    if cl.download != 0 {
        FS_FCloseFile(cl.download)?;
        cl.download = 0;
    }

    // call the prog function for removing a client
    // this will remove the body, among other things
    game_client_disconnect(sv, drop as c_int)?;

    // add the disconnect command
    SV_SendServerCommand!(sv, Some(drop), c"disconnect \"%s\"", reason.as_ptr())?;

    if sv.svs.clients[drop].netchan.remoteAddress.type_ == NA_BOT {
        SV_BotFreeClient(sv, drop as c_int)?;
    }

    // nuke user info
    SV_SetUserinfo(sv, drop as c_int, c"")?;

    // if this was the last client on the server, send a heartbeat
    // to the master so it is known the server is empty
    // send a heartbeat now so the master will get up to date info
    // if there is already a slot for this ip, reuse it
    let mut i = 0;
    while i < sv_maxclients.get().integer() {
        if sv.svs.clients[i as usize].state >= CS_CONNECTED {
            break;
        }
        i += 1;
    }
    if i == sv_maxclients.get().integer() {
        SV_Heartbeat(sv);
    }
    Ok(())
}

/// Sends the first message from the server to a connected client.
/// This will be sent on the initial connection and upon each new map load.
///
/// It will be resent if the client acknowledges a later message but has
/// the wrong gamestate.
pub(crate) fn SV_SendClientGameState(sv: &mut ServerState, cl: usize) -> ComResult<()> {
    let nullstate = entityState_t::default();
    // zeroed for each gamestate: a message ending on a byte boundary sends
    // one byte nothing wrote (MSG_WriteBits' cursize is (bit >> 3) + 1),
    // which in the C was whatever the stack held
    let mut msg = msg_t::with_capacity(MAX_MSGLEN);

    let svs = &mut sv.svs;
    let level = &sv.sv;
    let time = svs.time;
    let client = &mut svs.clients[cl];
    com_dprintf!(c!("SV_SendClientGameState() for %s\n"), client.name.as_ptr());
    com_dprintf!(c!("Going from CS_CONNECTED to CS_PRIMED for %s\n"), client.name.as_ptr());
    client.state = CS_PRIMED;
    client.pureAuthentic = 0;
    client.gotCP = 0;

    // when we receive the first packet from the client, we will
    // notice that it is from a different serverid and that the
    // gamestate message was not just sent, forcing a retransmit
    client.gamestateMessageNum = client.netchan.outgoingSequence;

    // NOTE, MRE: all server->client messages now acknowledge
    // let the client know which reliable clientCommands we have received
    MSG_WriteLong(&mut msg, client.lastClientCommand)?;

    // send any server commands waiting to be sent first.
    // we have to do this cause we send the client->reliableSequence
    // with a gamestate and it sets the clc.serverCommandSequence at
    // the client side
    SV_UpdateServerCommandsToClient(client, &mut msg)?;

    // send the gamestate
    MSG_WriteByte(&mut msg, svc_gamestate as c_int)?;
    MSG_WriteLong(&mut msg, client.reliableSequence)?;

    // write the configstrings
    for start in 0..MAX_CONFIGSTRINGS {
        let cs = level.configstring(start as usize);
        if !cs.is_empty() {
            MSG_WriteByte(&mut msg, svc_configstring as c_int)?;
            MSG_WriteShort(&mut msg, start)?;
            MSG_WriteBigString(&mut msg, cs)?;
        }
    }

    // write the baselines
    for e in &level.svEntities {
        let base = &e.baseline;
        if base.number == 0 {
            continue;
        }
        MSG_WriteByte(&mut msg, svc_baseline as c_int)?;
        MSG_WriteDeltaEntity(&mut msg, Some(&nullstate), Some(base), true)?;
    }

    MSG_WriteByte(&mut msg, svc_EOF as c_int)?;

    MSG_WriteLong(&mut msg, cl as c_int)?;

    // write the checksum feed
    MSG_WriteLong(&mut msg, level.checksumFeed)?;

    // deliver this to the client
    SV_SendMessageToClient(&mut msg, time, client)?;
    Ok(())
}

pub(crate) fn SV_ClientEnterWorld(sv: &mut ServerState, cl: usize, cmd: &usercmd_t) -> ComResult<()> {
    let time = sv.svs.time;
    let clientNum = cl as c_int;
    let client = &mut sv.svs.clients[cl];
    com_dprintf!(c!("Going from CS_PRIMED to CS_ACTIVE for %s\n"), client.name.as_ptr());
    client.state = CS_ACTIVE;

    // set up the entity for the client
    client.gentity = Some(cl);
    client.deltaMessage = -1;
    client.nextSnapshotTime = time; // generate a snapshot immediately
    client.lastUsercmd = *cmd;
    sv.edit_gentity(clientNum, |ent| ent.s.number = clientNum);

    // call the game begin function
    game_client_begin(sv, clientNum)?;
    Ok(())
}

/*
============================================================

CLIENT COMMAND EXECUTION

============================================================
*/

/// clear/free any download vars
pub(crate) fn SV_CloseDownload(cl: &mut Client) -> ComResult<()> {
    // EOF
    if cl.download != 0 {
        FS_FCloseFile(cl.download)?;
    }
    cl.download = 0;
    cl.downloadName[0] = 0;

    // Free the temporary buffer space
    for b in cl.downloadBlocks.iter_mut() {
        *b = None;
    }
    Ok(())
}

/// Abort a download if in progress
pub(crate) fn SV_StopDownload_f(sv: &mut ServerState, cl: usize) -> ComResult<()> {
    let client = &mut sv.svs.clients[cl];
    if client.downloadName[0] != 0 {
        com_dprintf!(c!("clientDownload: %d : file \"%s\" aborted\n"), cl as c_int, client.downloadName.as_ptr());
    }

    SV_CloseDownload(client)?;
    Ok(())
}

/// Downloads are finished
pub(crate) fn SV_DoneDownload_f(sv: &mut ServerState, cl: usize) -> ComResult<()> {
    com_dprintf!(c!("clientDownload: %s Done\n"), sv.svs.clients[cl].name.as_ptr());
    // resend the game state to update any clients that entered during the download
    SV_SendClientGameState(sv, cl)?;
    Ok(())
}

/// The argument will be the last acknowledged block from the client, it should be
/// the same as cl->downloadClientBlock
pub(crate) fn SV_NextDownload_f(sv: &mut ServerState, cl: usize) -> ComResult<()> {
    let block = c_atoi(&Cmd_Argv(1));
    let time = sv.svs.time;
    let client = &mut sv.svs.clients[cl];

    if block == client.downloadClientBlock {
        com_dprintf!(c!("clientDownload: %d : client acknowledge of block %d\n"), cl as c_int, block);

        // Find out if we are done.  A zero-length block indicates EOF
        if client.downloadBlockSize[win(client.downloadClientBlock)] == 0 {
            com_printf!(c!("clientDownload: %d : file \"%s\" completed\n"), cl as c_int, client.downloadName.as_ptr());
            SV_CloseDownload(client)?;
            return Ok(());
        }

        client.downloadSendTime = time;
        client.downloadClientBlock = client.downloadClientBlock.wrapping_add(1);
        return Ok(());
    }
    // We aren't getting an acknowledge for the correct block, drop the client
    // FIXME: this is bad... the client will never parse the disconnect message
    //			because the cgame isn't loaded yet
    SV_DropClient(sv, cl, c"broken download")?;
    Ok(())
}

pub(crate) fn SV_BeginDownload_f(sv: &mut ServerState, cl: usize) -> ComResult<()> {
    let client = &mut sv.svs.clients[cl];
    // Kill any existing download
    SV_CloseDownload(client)?;

    // cl->downloadName is non-zero now, SV_WriteDownloadToClient will see this and open
    // the file itself
    Q_strncpyz(&mut client.downloadName, &Cmd_Argv(1));
    Ok(())
}

/// Whether name is a .pk3 the server references (FS_ReferencedPakNames, the
/// list it sent the client). Nothing else may be downloaded: the name comes
/// from the client, and FS_SV_FOpenFileRead opens any file under the home or
/// base path, ".." included (CVE-2006-2082, fixed in 1.32c).
pub fn SV_IsDownloadablePak(name: &CStr) -> bool {
    let bytes = name.to_bytes();
    let len = bytes.len();
    if len <= 4 || len >= MAX_QPATH as usize {
        return false;
    }
    let ext = CStr::from_bytes_until_nul(&name.to_bytes_with_nul()[len - 4..]).unwrap_or(c"");
    if Q_stricmp(ext, c".pk3") != 0 {
        return false;
    }
    if bytes.windows(2).any(|w| w == b"..") || bytes.contains(&b':') || bytes.contains(&b'\\') {
        return false;
    }
    // without ".pk3"
    let pakName = CString::new(&bytes[..len - 4]).unwrap_or_default();

    let refs = FS_ReferencedPakNames();
    let refs = refs.to_bytes();
    let mut p = 0;
    while p < refs.len() {
        while p < refs.len() && refs[p] == b' ' {
            p += 1;
        }
        let mut end = p;
        while end < refs.len() && refs[end] != b' ' {
            end += 1;
        }
        let i = end - p;
        if i > 0 && i < MAX_QPATH as usize {
            let refName = CString::new(&refs[p..end]).unwrap_or_default();
            if FS_FilenameCompare(&refName, &pakName) == 0 {
                return true;
            }
        }
        p = end;
    }
    false
}

/// Check to see if the client wants a file, open it if needed and start pumping the client
/// Fill up msg with data
pub(crate) fn SV_WriteDownloadToClient(time: c_int, clientNum: c_int, cl: &mut Client, msg: &mut msg_t) -> ComResult<()> {
    let mut errorMessage = [0 as c_char; 1024];

    if cl.downloadName[0] == 0 {
        return Ok(()); // Nothing being downloaded
    }

    if cl.download == 0 {
        // We open the file here
        let downloadName = cstr(&cl.downloadName).to_owned();

        com_printf!(c!("clientDownload: %d : begining \"%s\"\n"), clientNum, downloadName.as_ptr());

        // FS_idPak compares names without the extension
        let mut pakName = downloadName.to_bytes();
        if pakName.len() > 4 {
            let ext = CStr::from_bytes_until_nul(&downloadName.to_bytes_with_nul()[pakName.len() - 4..]).unwrap_or(c"");
            if Q_stricmp(ext, c".pk3") == 0 {
                pakName = &pakName[..pakName.len() - 4];
            }
        }
        let pakName = CString::new(pakName).unwrap_or_default();

        let missionPack = FS_idPak(&pakName, c"missionpack");
        let idPack = missionPack || FS_idPak(&pakName, c"baseq3");

        let refuse = sv_allowDownload.get().integer() == 0
            || idPack
            || !SV_IsDownloadablePak(&downloadName)
            || {
                let (size, handle) = FS_SV_FOpenFileRead(&downloadName)?;
                cl.downloadSize = size;
                cl.download = handle;
                cl.downloadSize <= 0
            };
        if refuse {
            // cannot auto-download file
            if idPack {
                com_printf!(
                    c!("clientDownload: %d : \"%s\" cannot download id pk3 files\n"),
                    clientNum,
                    downloadName.as_ptr(),
                );
                if missionPack {
                    com_sprintf!(
                        &mut errorMessage,
                        c"Cannot autodownload Team Arena file \"%s\"\nThe Team Arena mission pack can be found in your local game store.",
                        &downloadName,
                    );
                } else {
                    com_sprintf!(&mut errorMessage, c"Cannot autodownload id pk3 file \"%s\"", &downloadName);
                }
            } else if sv_allowDownload.get().integer() == 0 {
                com_printf!(c!("clientDownload: %d : \"%s\" download disabled"), clientNum, downloadName.as_ptr());
                if sv_pure.get().integer() != 0 {
                    com_sprintf!(
                        &mut errorMessage,
                        c"Could not download \"%s\" because autodownloading is disabled on the server.\n\nYou will need to get this file elsewhere before you can connect to this pure server.\n",
                        &downloadName,
                    );
                } else {
                    com_sprintf!(
                        &mut errorMessage,
                        c"Could not download \"%s\" because autodownloading is disabled on the server.\n\nThe server you are connecting to is not a pure server, set autodownload to No in your settings and you might be able to join the game anyway.\n",
                        &downloadName,
                    );
                }
            } else if !SV_IsDownloadablePak(&downloadName) {
                com_printf!(
                    c!("clientDownload: %d : \"%s\" is not a referenced pk3, refused\n"),
                    clientNum,
                    downloadName.as_ptr(),
                );
                com_sprintf!(
                    &mut errorMessage,
                    c"File \"%s\" is not a pk3 this server uses; it cannot be downloaded.\n",
                    &downloadName,
                );
            } else {
                // NOTE TTimo this is NOT supposed to happen unless bug in our filesystem scheme?
                //   if the pk3 is referenced, it must have been found somewhere in the filesystem
                com_printf!(
                    c!("clientDownload: %d : \"%s\" file not found on server\n"),
                    clientNum,
                    downloadName.as_ptr(),
                );
                com_sprintf!(
                    &mut errorMessage,
                    c"File \"%s\" not found on server for autodownloading.\n",
                    &downloadName,
                );
            }
            MSG_WriteByte(msg, svc_download as c_int)?;
            MSG_WriteShort(msg, 0)?; // client is expecting block zero
            MSG_WriteLong(msg, -1)?; // illegal file size
            MSG_WriteString(msg, cstr(&errorMessage))?;

            cl.downloadName[0] = 0;
            return Ok(());
        }

        // Init
        cl.downloadXmitBlock = 0;
        cl.downloadClientBlock = 0;
        cl.downloadCurrentBlock = 0;
        cl.downloadCount = 0;
        cl.downloadEOF = 0;
    }

    // Perform any reads that we need to
    while cl.downloadCurrentBlock.wrapping_sub(cl.downloadClientBlock) < MAX_DOWNLOAD_WINDOW
        && cl.downloadSize != cl.downloadCount
    {
        let curindex = win(cl.downloadCurrentBlock);

        let block = cl.downloadBlocks[curindex].get_or_insert_with(|| vec![0u8; MAX_DOWNLOAD_BLKSIZE as usize]);

        cl.downloadBlockSize[curindex] = FS_Read(block, cl.download)?;

        if cl.downloadBlockSize[curindex] < 0 {
            // EOF right now
            cl.downloadCount = cl.downloadSize;
            break;
        }

        cl.downloadCount = cl.downloadCount.wrapping_add(cl.downloadBlockSize[curindex]);

        // Load in next block
        cl.downloadCurrentBlock = cl.downloadCurrentBlock.wrapping_add(1);
    }

    // Check to see if we have eof condition and add the EOF block
    if cl.downloadCount == cl.downloadSize
        && cl.downloadEOF == 0
        && cl.downloadCurrentBlock.wrapping_sub(cl.downloadClientBlock) < MAX_DOWNLOAD_WINDOW
    {
        cl.downloadBlockSize[win(cl.downloadCurrentBlock)] = 0;
        cl.downloadCurrentBlock = cl.downloadCurrentBlock.wrapping_add(1);

        cl.downloadEOF = 1; // We have added the EOF block
    }

    // Loop up to window size times based on how many blocks we can fit in the
    // client snapMsec and rate

    // based on the rate, how many bytes can we fit in the snapMsec time of the client
    // normal rate / snapshotMsec calculation
    let mut rate = cl.rate;
    if sv_maxRate.get().integer() != 0 {
        if sv_maxRate.get().integer() < 1000 {
            Cvar_Set(c"sv_MaxRate", c"1000")?;
        }
        if sv_maxRate.get().integer() < rate {
            rate = sv_maxRate.get().integer();
        }
    }

    let mut blockspersnap: c_int = if rate == 0 {
        1
    } else {
        (rate.wrapping_mul(cl.snapshotMsec) / 1000 + MAX_DOWNLOAD_BLKSIZE) / MAX_DOWNLOAD_BLKSIZE
    };

    if blockspersnap < 0 {
        blockspersnap = 1;
    }

    while blockspersnap != 0 {
        blockspersnap -= 1;
        // Write out the next section of the file, if we have already reached our window,
        // automatically start retransmitting

        if cl.downloadClientBlock == cl.downloadCurrentBlock {
            return Ok(()); // Nothing to transmit
        }

        if cl.downloadXmitBlock == cl.downloadCurrentBlock {
            // We have transmitted the complete window, should we start resending?

            //FIXME:  This uses a hardcoded one second timeout for lost blocks
            //the timeout should be based on client rate somehow
            if time.wrapping_sub(cl.downloadSendTime) > 1000 {
                cl.downloadXmitBlock = cl.downloadClientBlock;
            } else {
                return Ok(());
            }
        }

        // Send current block
        let curindex = win(cl.downloadXmitBlock);

        MSG_WriteByte(msg, svc_download as c_int)?;
        MSG_WriteShort(msg, cl.downloadXmitBlock)?;

        // block zero is special, contains file size
        if cl.downloadXmitBlock == 0 {
            MSG_WriteLong(msg, cl.downloadSize)?;
        }

        MSG_WriteShort(msg, cl.downloadBlockSize[curindex])?;

        // Write the block
        if cl.downloadBlockSize[curindex] != 0 {
            let block = cl.downloadBlocks[curindex].as_deref().unwrap_or(&[]);
            MSG_WriteData(msg, block.get(..cl.downloadBlockSize[curindex] as usize).unwrap_or(&[]))?;
        }

        com_dprintf!(c!("clientDownload: %d : writing block %d\n"), clientNum, cl.downloadXmitBlock);

        // Move on to the next block
        // It will get sent with next snap shot.  The rate will keep us in line.
        cl.downloadXmitBlock = cl.downloadXmitBlock.wrapping_add(1);

        cl.downloadSendTime = time;
    }
    Ok(())
}

/// The client is going to disconnect, so remove the connection immediately  FIXME: move to game?
pub(crate) fn SV_Disconnect_f(sv: &mut ServerState, cl: usize) -> ComResult<()> {
    SV_DropClient(sv, cl, c"disconnected")?;
    Ok(())
}

/// If we are pure, disconnect the client if they do no meet the following conditions:
///
/// 1. the first two checksums match our view of cgame and ui
/// 2. there are no any additional checksums that we do not have
///
/// This routine would be a bit simpler with a goto but i abstained
pub(crate) fn SV_VerifyPaks_f(sv: &mut ServerState, cl: usize) -> ComResult<()> {
    let mut nChkSum1: c_int;
    let mut nChkSum2: c_int;
    let mut nClientPaks: c_int;
    let mut nServerPaks: c_int;
    let mut nCurArg: c_int;
    let mut pArg: CString;
    let mut bGood: bool;
    let mut nClientChkSum = [0 as c_int; 1024];
    let mut nServerChkSum = [0 as c_int; 1024];

    // if we are pure, we "expect" the client to load certain things from
    // certain pk3 files, namely we want the client to have loaded the
    // ui and cgame that we think should be loaded based on the pure setting
    //
    if sv_pure.get().integer() != 0 {
        nChkSum1 = 0;
        nChkSum2 = 0;
        // we run the game, so determine which cgame and ui the client "should" be running
        bGood = match FS_FileIsInPAK(c"vm/cgame.qvm")? {
            Some(sum) => {
                nChkSum1 = sum;
                true
            }
            None => false,
        };
        if bGood {
            bGood = match FS_FileIsInPAK(c"vm/ui.qvm")? {
                Some(sum) => {
                    nChkSum2 = sum;
                    true
                }
                None => false,
            };
        }

        nClientPaks = Cmd_Argc();

        // start at arg 2 ( skip serverId cl_paks )
        nCurArg = 1;

        pArg = Cmd_Argv(nCurArg);
        nCurArg += 1;
        // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=475
        // we may get incoming cp sequences from a previous checksumFeed, which we need to ignore
        // since serverId is a frame count, it always goes up
        if c_atoi(&pArg) < sv.sv.checksumFeedServerId {
            com_dprintf!(c!("ignoring outdated cp command from client %s\n"), sv.svs.clients[cl].name.as_ptr());
            return Ok(());
        }

        // we basically use this while loop to avoid using 'goto' :)
        while bGood {
            // must be at least 6: "cl_paks cgame ui @ firstref ... numChecksums"
            // numChecksums is encoded
            if nClientPaks < 6 {
                bGood = false;
                break;
            }
            // verify first to be the cgame checksum
            pArg = Cmd_Argv(nCurArg);
            nCurArg += 1;
            if pArg.to_bytes().first() == Some(&b'@') || c_atoi(&pArg) != nChkSum1 {
                bGood = false;
                break;
            }
            // verify the second to be the ui checksum
            pArg = Cmd_Argv(nCurArg);
            nCurArg += 1;
            if pArg.to_bytes().first() == Some(&b'@') || c_atoi(&pArg) != nChkSum2 {
                bGood = false;
                break;
            }
            // should be sitting at the delimeter now
            pArg = Cmd_Argv(nCurArg);
            nCurArg += 1;
            if pArg.to_bytes().first() != Some(&b'@') {
                bGood = false;
                break;
            }
            // store checksums since tokenization is not re-entrant
            let mut i: c_int = 0;
            while nCurArg < nClientPaks {
                nClientChkSum[i as usize] = c_atoi(&Cmd_Argv(nCurArg));
                nCurArg += 1;
                i += 1;
            }

            // store number to compare against (minus one cause the last is the number of checksums)
            nClientPaks = i - 1;

            // make sure none of the client check sums are the same
            // so the client can't send 5 the same checksums
            'outer: for i in 0..nClientPaks {
                for j in 0..nClientPaks {
                    if i == j {
                        continue;
                    }
                    if nClientChkSum[i as usize] == nClientChkSum[j as usize] {
                        bGood = false;
                        break 'outer;
                    }
                }
            }
            if !bGood {
                break;
            }

            // get the pure checksums of the pk3 files loaded by the server
            let pPaks = FS_LoadedPakPureChecksums();
            Cmd_TokenizeString(&pPaks);
            nServerPaks = Cmd_Argc();
            if nServerPaks > 1024 {
                nServerPaks = 1024;
            }

            for i in 0..nServerPaks {
                nServerChkSum[i as usize] = c_atoi(&Cmd_Argv(i));
            }

            // check if the client has provided any pure checksums of pk3 files not loaded by the server
            for i in 0..nClientPaks {
                let mut j = 0;
                while j < nServerPaks {
                    if nClientChkSum[i as usize] == nServerChkSum[j as usize] {
                        break;
                    }
                    j += 1;
                }
                if j >= nServerPaks {
                    bGood = false;
                    break;
                }
            }
            if !bGood {
                break;
            }

            // check if the number of checksums was correct
            nChkSum1 = sv.sv.checksumFeed;
            for i in 0..nClientPaks {
                nChkSum1 ^= nClientChkSum[i as usize];
            }
            nChkSum1 ^= nClientPaks;
            if nChkSum1 != nClientChkSum[nClientPaks as usize] {
                bGood = false;
                break;
            }

            // break out
            break;
        }

        let client = &mut sv.svs.clients[cl];
        client.gotCP = 1;

        if bGood {
            client.pureAuthentic = 1;
        } else {
            client.pureAuthentic = 0;
            client.nextSnapshotTime = -1;
            client.state = CS_ACTIVE;
            SV_SendClientSnapshot(sv, cl)?;
            SV_DropClient(sv, cl, c"Unpure client detected. Invalid .PK3 files referenced!")?;
        }
    }
    Ok(())
}

pub(crate) fn SV_ResetPureClient_f(sv: &mut ServerState, cl: usize) -> ComResult<()> {
    let client = &mut sv.svs.clients[cl];
    client.pureAuthentic = 0;
    client.gotCP = 0;
    Ok(())
}

/// Pull specific info from a newly changed userinfo string
/// into a more C friendly form.
pub(crate) fn SV_UserinfoChanged(cl: &mut Client) {
    // name for C code
    Q_strncpyz(&mut cl.name, &Info_ValueForKey(cstr(&cl.userinfo), c"name"));

    // rate command

    // if the client is on the same subnet as the server and we aren't running an
    // internet public server, assume they don't need a rate choke
    if Sys_IsLANAddress(cl.netchan.remoteAddress) != 0
        && com_dedicated.get().integer() != 2
        && sv_lanForceRate.get().integer() == 1
    {
        cl.rate = 99999; // lans should not rate limit
    } else {
        let val = Info_ValueForKey(cstr(&cl.userinfo), c"rate");
        if !val.is_empty() {
            let i = c_atoi(&val);
            cl.rate = i;
            if cl.rate < 1000 {
                cl.rate = 1000;
            } else if cl.rate > 90000 {
                cl.rate = 90000;
            }
        } else {
            cl.rate = 3000;
        }
    }
    let val = Info_ValueForKey(cstr(&cl.userinfo), c"handicap");
    if !val.is_empty() {
        let i = c_atoi(&val);
        if i <= 0 || i > 100 || val.to_bytes().len() > 4 {
            Info_SetValueForKey(&mut cl.userinfo, c"handicap", c"100");
        }
    }

    // snaps command
    let val = Info_ValueForKey(cstr(&cl.userinfo), c"snaps");
    if !val.is_empty() {
        let mut i = c_atoi(&val);
        if i < 1 {
            i = 1;
        } else if i > 30 {
            i = 30;
        }
        cl.snapshotMsec = 1000 / i;
    } else {
        cl.snapshotMsec = 50;
    }

    // TTimo
    // maintain the IP information
    // this is set in SV_DirectConnect (directly on the server, not transmitted), may be lost when client updates it's userinfo
    // the banning code relies on this being consistently present
    let val = Info_ValueForKey(cstr(&cl.userinfo), c"ip");
    if val.is_empty() {
        //Com_DPrintf("Maintain IP in userinfo for '%s'\n", cl->name);
        if NET_IsLocalAddress(cl.netchan.remoteAddress) == 0 {
            Info_SetValueForKey(&mut cl.userinfo, c"ip", &NET_AdrToString(cl.netchan.remoteAddress));
        } else {
            // force the "ip" info key to "localhost" for local clients
            Info_SetValueForKey(&mut cl.userinfo, c"ip", c"localhost");
        }
    }
}

pub(crate) fn SV_UpdateUserinfo_f(sv: &mut ServerState, cl: usize) -> ComResult<()> {
    let client = &mut sv.svs.clients[cl];
    Q_strncpyz(&mut client.userinfo, &Cmd_Argv(1));

    SV_UserinfoChanged(client);
    // call prog code to allow overrides
    game_client_userinfo_changed(sv, cl as c_int)?;
    Ok(())
}

/// A client command of the server's own: the client's slot, then the
/// command's arguments (Cmd_Argv)
pub struct ucmd_t {
    pub name: &'static CStr,
    pub func: fn(&mut ServerState, usize) -> ComResult<()>,
}

pub(crate) static ucmds: [ucmd_t; 8] = [
    ucmd_t { name: c"userinfo", func: SV_UpdateUserinfo_f },
    ucmd_t { name: c"disconnect", func: SV_Disconnect_f },
    ucmd_t { name: c"cp", func: SV_VerifyPaks_f },
    ucmd_t { name: c"vdr", func: SV_ResetPureClient_f },
    ucmd_t { name: c"download", func: SV_BeginDownload_f },
    ucmd_t { name: c"nextdl", func: SV_NextDownload_f },
    ucmd_t { name: c"stopdl", func: SV_StopDownload_f },
    ucmd_t { name: c"donedl", func: SV_DoneDownload_f },
];

/// Also called by bot code
pub(crate) fn SV_ExecuteClientCommand(sv: &mut ServerState, cl: usize, s: &CStr, clientOK: c_int) -> ComResult<()> {
    let mut bProcessed = false;
    let mut found = false;

    Cmd_TokenizeString(s);

    // see if it is a server level command
    let argv0 = Cmd_Argv(0);
    for u in ucmds.iter() {
        if *argv0 == *u.name {
            (u.func)(sv, cl)?;
            bProcessed = true;
            found = true;
            break;
        }
    }

    if clientOK != 0 {
        // pass unknown strings to the game
        if !found && sv.sv.state == SvState::Game {
            game_client_command(sv, cl as c_int)?;
        }
    } else if !bProcessed {
        com_dprintf!(c!("client text ignored for %s: %s\n"), sv.svs.clients[cl].name.as_ptr(), Cmd_Argv(0).as_ptr());
    }
    Ok(())
}

pub(crate) fn SV_ClientCommand(sv: &mut ServerState, cl: usize, msg: &mut msg_t) -> ComResult<c_int> {
    let mut clientOk = 1;

    let seq = MSG_ReadLong(msg)?;
    let s = MSG_ReadString(msg)?;

    let time = sv.svs.time;
    let client = &mut sv.svs.clients[cl];

    // see if we have already executed it
    if client.lastClientCommand >= seq {
        return Ok(1);
    }

    com_dprintf!(c!("clientCommand: %s : %i : %s\n"), client.name.as_ptr(), seq, s.as_ptr());

    // drop the connection if we have somehow lost commands
    if seq > client.lastClientCommand.wrapping_add(1) {
        com_printf!(
            c!("Client %s lost %i clientCommands\n"),
            client.name.as_ptr(),
            seq.wrapping_sub(client.lastClientCommand).wrapping_add(1),
        );
        SV_DropClient(sv, cl, c"Lost reliable commands")?;
        return Ok(0);
    }

    // malicious users may try using too many string commands
    // to lag other players.  If we decide that we want to stall
    // the command, we will stop processing the rest of the packet,
    // including the usercmd.  This causes flooders to lag themselves
    // but not other people
    // We don't do this when the client hasn't been active yet since its
    // normal to spam a lot of commands when downloading
    if com_cl_running.get().integer() == 0
        && client.state >= CS_ACTIVE
        && sv_floodProtect.get().integer() != 0
        && time < client.nextReliableTime
    {
        // ignore any other text messages from this client but let them keep playing
        // TTimo - moved the ignored verbose to the actual processing in SV_ExecuteClientCommand, only printing if the core doesn't intercept
        clientOk = 0;
    }

    // don't allow another command for one second
    client.nextReliableTime = time.wrapping_add(1000);

    SV_ExecuteClientCommand(sv, cl, &s, clientOk)?;

    let client = &mut sv.svs.clients[cl];
    client.lastClientCommand = seq;
    com_sprintf!(&mut client.lastClientCommandString, c"%s", &s);

    Ok(1) // continue procesing
}

//==================================================================================

/// Also called by bot code
pub(crate) fn SV_ClientThink(sv: &mut ServerState, cl: usize, cmd: &usercmd_t) -> ComResult<()> {
    let client = &mut sv.svs.clients[cl];
    client.lastUsercmd = *cmd;

    if client.state != CS_ACTIVE {
        return Ok(()); // may have been kicked during the last usercmd
    }

    game_client_think(sv, cl as c_int)?;
    Ok(())
}

/// The message usually contains all the movement commands
/// that were in the last three packets, so that the information
/// in dropped packets can be recovered.
///
/// On very fast clients, there may be multiple usercmd packed into
/// each of the backup packets.
pub(crate) fn SV_UserMove(sv: &mut ServerState, cl: usize, msg: &mut msg_t, delta: c_int) -> ComResult<()> {
    let nullcmd = usercmd_t::default();
    let mut cmds: [usercmd_t; MAX_PACKET_USERCMDS as usize] = std::array::from_fn(|_| usercmd_t::default());

    let time = sv.svs.time;
    let checksumFeed = sv.sv.checksumFeed;
    let client = &mut sv.svs.clients[cl];
    if delta != 0 {
        client.deltaMessage = client.messageAcknowledge;
    } else {
        client.deltaMessage = -1;
    }

    let cmdCount = MSG_ReadByte(msg)?;

    if cmdCount < 1 {
        com_printf!(c!("cmdCount < 1\n"));
        return Ok(());
    }

    if cmdCount > MAX_PACKET_USERCMDS {
        com_printf!(c!("cmdCount > MAX_PACKET_USERCMDS\n"));
        return Ok(());
    }

    // use the checksum feed in the key
    let mut key = checksumFeed;
    // also use the message acknowledge
    key ^= client.messageAcknowledge;
    // also use the last acknowledged server command in the key
    let ack = (client.reliableAcknowledge & (MAX_RELIABLE_COMMANDS - 1)) as usize;
    key ^= Com_HashKey(&client.reliableCommands[ack], 32);

    for i in 0..cmdCount as usize {
        let (done, rest) = cmds.split_at_mut(i);
        let oldcmd = done.last().unwrap_or(&nullcmd);
        MSG_ReadDeltaUsercmdKey(msg, key, oldcmd, &mut rest[0])?;
    }

    // save time for ping calculation
    let frame = (client.messageAcknowledge & PACKET_MASK) as usize;
    client.frames[frame].messageAcked = time;

    // TTimo
    // catch the no-cp-yet situation before SV_ClientEnterWorld
    // if CS_ACTIVE, then it's time to trigger a new gamestate emission
    // if not, then we are getting remaining parasite usermove commands, which we should ignore
    if sv_pure.get().integer() != 0 && client.pureAuthentic == 0 && client.gotCP == 0 {
        if client.state == CS_ACTIVE {
            // we didn't get a cp yet, don't assume anything and just send the gamestate all over again
            com_dprintf!(
                c!("%s: didn't get cp command, resending gamestate\n"),
                client.name.as_ptr(),
                client.state as c_int,
            );
            SV_SendClientGameState(sv, cl)?;
        }
        return Ok(());
    }

    // if this is the first usercmd we have received
    // this gamestate, put the client into the world
    if client.state == CS_PRIMED {
        SV_ClientEnterWorld(sv, cl, &cmds[0])?;
        // the moves can be processed normaly
    }

    // a bad cp command was sent, drop the client
    let client = &sv.svs.clients[cl];
    if sv_pure.get().integer() != 0 && client.pureAuthentic == 0 {
        SV_DropClient(sv, cl, c"Cannot validate pure client!")?;
        return Ok(());
    }

    if client.state != CS_ACTIVE {
        sv.svs.clients[cl].deltaMessage = -1;
        return Ok(());
    }

    // usually, the first couple commands will be duplicates
    // of ones we have previously received, but the servertimes
    // in the commands will cause them to be immediately discarded
    for i in 0..cmdCount as usize {
        // if this is a cmd from before a map_restart ignore it
        if cmds[i].serverTime > cmds[(cmdCount - 1) as usize].serverTime {
            continue;
        }
        // extremely lagged or cmd from before a map_restart
        //if ( cmds[i].serverTime > svs.time + 3000 ) {
        //	continue;
        //}
        // don't execute if this is an old cmd which is already executed
        // these old cmds are included when cl_packetdup > 0
        if cmds[i].serverTime <= sv.svs.clients[cl].lastUsercmd.serverTime {
            continue;
        }
        SV_ClientThink(sv, cl, &cmds[i])?;
    }
    Ok(())
}

/*
===========================================================================

USER CMD EXECUTION

===========================================================================
*/

/// Parse a client packet
pub(crate) fn SV_ExecuteClientMessage(sv: &mut ServerState, cl: usize, msg: &mut msg_t) -> ComResult<()> {
    let mut c: c_int;

    MSG_Bitstream(msg);

    let serverId = MSG_ReadLong(msg)?;
    let messageAcknowledge = MSG_ReadLong(msg)?;
    sv.svs.clients[cl].messageAcknowledge = messageAcknowledge;

    if messageAcknowledge < 0 {
        // usually only hackers create messages like this
        // it is more annoying for them to let them hanging
        #[cfg(debug_assertions)]
        SV_DropClient(sv, cl, c"DEBUG: illegible client message")?;
        return Ok(());
    }

    let reliableAcknowledge = MSG_ReadLong(msg)?;
    sv.svs.clients[cl].reliableAcknowledge = reliableAcknowledge;

    // NOTE: when the client message is fux0red the acknowledgement numbers
    // can be out of range, this could cause the server to send thousands of server
    // commands which the server thinks are not yet acknowledged in SV_UpdateServerCommandsToClient
    if reliableAcknowledge < sv.svs.clients[cl].reliableSequence.wrapping_sub(MAX_RELIABLE_COMMANDS) {
        // usually only hackers create messages like this
        // it is more annoying for them to let them hanging
        #[cfg(debug_assertions)]
        SV_DropClient(sv, cl, c"DEBUG: illegible client message")?;
        let client = &mut sv.svs.clients[cl];
        client.reliableAcknowledge = client.reliableSequence;
        return Ok(());
    }
    // if this is a usercmd from a previous gamestate,
    // ignore it or retransmit the current gamestate
    //
    // if the client was downloading, let it stay at whatever serverId and
    // gamestate it was at.  This allows it to keep downloading even when
    // the gamestate changes.  After the download is finished, we'll
    // notice and send it a new game state
    //
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=536
    // don't drop as long as previous command was a nextdl, after a dl is done, downloadName is set back to ""
    // but we still need to read the next message to move to next download or send gamestate
    // I don't like this hack though, it must have been working fine at some point, suspecting the fix is somewhere else
    let client = &sv.svs.clients[cl];
    if serverId != sv.sv.serverId
        && client.downloadName[0] == 0
        && !cstr(&client.lastClientCommandString).to_bytes().windows(6).any(|w| w == b"nextdl")
    {
        if serverId >= sv.sv.restartedServerId && serverId < sv.sv.serverId {
            // TTimo - use a comparison here to catch multiple map_restart
            // they just haven't caught the map_restart yet
            com_dprintf!(c!("%s : ignoring pre map_restart / outdated client message\n"), client.name.as_ptr());
            return Ok(());
        }
        // if we can tell that the client has dropped the last
        // gamestate we sent them, resend it
        if client.messageAcknowledge > client.gamestateMessageNum {
            com_dprintf!(c!("%s : dropped gamestate, resending\n"), client.name.as_ptr());
            SV_SendClientGameState(sv, cl)?;
        }
        return Ok(());
    }

    // read optional clientCommand strings
    loop {
        c = MSG_ReadByte(msg)?;
        if c == clc_EOF as c_int {
            break;
        }
        if c != clc_clientCommand as c_int {
            break;
        }
        if SV_ClientCommand(sv, cl, msg)? == 0 {
            return Ok(()); // we couldn't execute it because of the flood protection
        }
        if sv.svs.clients[cl].state == CS_ZOMBIE {
            return Ok(()); // disconnect command
        }
    }

    // read the usercmd_t
    if c == clc_move as c_int {
        SV_UserMove(sv, cl, msg, 1)?;
    } else if c == clc_moveNoDelta as c_int {
        SV_UserMove(sv, cl, msg, 0)?;
    } else if c != clc_EOF as c_int {
        com_printf!(c!("WARNING: bad command byte for client %i\n"), cl as c_int);
    }
    //	if ( msg->readcount != msg->cursize ) {
    //		Com_Printf( "WARNING: Junk at end of packet for client %i\n", cl - svs.clients );
    //	}
    Ok(())
}
