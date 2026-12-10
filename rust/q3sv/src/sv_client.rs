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
//! A client is its slot number (`cl - svs.clients` in the C). The
//! functions that can call into the game (dropping, connecting, client
//! commands, moves) take the server's state in pieces between those calls
//! (crate::state); the others take it from their caller.
//!
//! `SV_ExecuteClientMessage` drops a client for an illegible message only
//! `#ifndef NDEBUG`: here when debug assertions are on (the CMake Release
//! build defines NDEBUG, the Debug build does not).
//!
//! SV_IsDownloadablePak is this fork's fix for CVE-2006-2082.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::com_err;
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr::null_mut;

use q3shared::c;
use q3shared::libc::{atoi, rand, snprintf, strchr, strcmp, strlen, strstr};
use q3shared::q_shared::{Info_SetValueForKey, Info_ValueForKey, Q_stricmp, Q_strncpyz, ShortSwap};
use qcommon::cmd::{Cmd_Argc, Cmd_Argv, Cmd_TokenizeString};
use qcommon::common::{com_cl_running, com_dedicated, Com_HashKey, Z_Free, Z_Malloc};
use qcommon::cvar::{Cvar_Get, Cvar_Set, Cvar_VariableValue};
use qcommon::files::{
    FS_FCloseFile, FS_FileIsInPAK, FS_FilenameCompare, FS_LoadedPakPureChecksums, FS_Read, FS_ReferencedPakNames,
    FS_SV_FOpenFileRead, FS_idPak,
};
use qcommon::msg::{
    MSG_Bitstream, MSG_Init, MSG_ReadByte, MSG_ReadDeltaUsercmdKey, MSG_ReadLong, MSG_ReadString, MSG_WriteBigString,
    MSG_WriteByte, MSG_WriteData, MSG_WriteDeltaEntity, MSG_WriteLong, MSG_WriteShort, MSG_WriteString,
};
use qcommon::net_chan::{
    NET_AdrToString, NET_CompareAdr, NET_CompareBaseAdr, NET_IsLocalAddress, NET_StringToAdr, Netchan_Setup, NA_BAD,
    NA_BOT, NS_SERVER,
};
use qcommon::vm::vm_call;

use crate::engine::Sys_IsLANAddress;
use crate::state::{state, Client, ServerState, SvState};
use crate::sv_bot::SV_BotFreeClient;
use crate::sv_ccmds::SV_Heartbeat_f;
use crate::sv_game::SV_GentityNum;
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
pub(crate) unsafe fn SV_GetChallenge(st: &mut ServerState, from: netadr_t) -> ComResult<()> {
    let svs = &mut st.svs;
    // ignore if we are in single player
    if Cvar_VariableValue(c!("g_gametype")) == GT_SINGLE_PLAYER as f32
        || Cvar_VariableValue(c!("ui_singlePlayerActive")) != 0.0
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

        let r1 = rand();
        let r2 = rand();
        challenge.challenge = ((r1 << 16) ^ r2) ^ svs.time;
        challenge.adr = from;
        challenge.firstTime = svs.time;
        challenge.time = svs.time;
        challenge.connected = 0;
        i = oldest;
    }
    let challenge = &mut svs.challenges[i as usize] as *mut challenge_t;

    // if they are on a lan address, send the challengeResponse immediately
    if Sys_IsLANAddress(from) != 0 {
        (*challenge).pingTime = svs.time;
        net_out_of_band_print!(NS_SERVER, from, c!("challengeResponse %i"), (*challenge).challenge);
        return Ok(());
    }

    // look up the authorize server's IP
    if svs.authorizeAddress.ip[0] == 0 && svs.authorizeAddress.type_ != NA_BAD {
        com_printf!(c!("Resolving %s\n"), AUTHORIZE_SERVER_NAME.as_ptr());
        if NET_StringToAdr(AUTHORIZE_SERVER_NAME.as_ptr() as *const c_char, &mut svs.authorizeAddress) == 0 {
            com_printf!(c!("Couldn't resolve address\n"));
            return Ok(());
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

    // if they have been challenging for a long time and we
    // haven't heard anything from the authorize server, go ahead and
    // let them in, assuming the id server is down
    if svs.time.wrapping_sub((*challenge).firstTime) > AUTHORIZE_TIMEOUT {
        com_dprintf!(c!("authorize server timed out\n"));

        (*challenge).pingTime = svs.time;
        net_out_of_band_print!(NS_SERVER, (*challenge).adr, c!("challengeResponse %i"), (*challenge).challenge);
        return Ok(());
    }

    // otherwise send their ip to the authorize server
    if svs.authorizeAddress.type_ != NA_BAD {
        let mut game = [0 as c_char; 1024];

        com_dprintf!(c!("sending getIpAuthorize for %s\n"), NET_AdrToString(from));

        Q_strncpyz(game.as_mut_ptr(), BASEGAME.as_ptr() as *const c_char, game.len() as c_int);
        let fs = Cvar_Get(c!("fs_game"), c!(""), CVAR_INIT | CVAR_SYSTEMINFO)?;
        if !fs.is_null() && *(*fs).string != 0 {
            Q_strncpyz(game.as_mut_ptr(), (*fs).string, game.len() as c_int);
        }

        // the 0 is for backwards compatibility with obsolete sv_allowanonymous flags
        // getIpAuthorize <challenge> <IP> <game> 0 <auth-flag>
        net_out_of_band_print!(
            NS_SERVER,
            svs.authorizeAddress,
            c!("getIpAuthorize %i %i.%i.%i.%i %s 0 %s"),
            svs.challenges[i as usize].challenge,
            from.ip[0] as c_int,
            from.ip[1] as c_int,
            from.ip[2] as c_int,
            from.ip[3] as c_int,
            game.as_ptr(),
            sv_strictAuth.get().string_ptr(),
        );
    }
    Ok(())
}

/// NET_OutOfBandPrint(NS_SERVER, adr, ret) with `ret` as the format and no
/// arguments: sent unless it holds a conversion (see the module doc).
unsafe fn oob_print_as_format(adr: netadr_t, ret: *const c_char) {
    let mut p = ret;
    while *p != 0 {
        if *p == b'%' as c_char {
            if *p.add(1) != b'%' as c_char {
                return;
            }
            p = p.add(1);
        }
        p = p.add(1);
    }
    net_out_of_band_print!(NS_SERVER, adr, ret);
}

/// A packet has been returned from the authorize server.
/// If we have a challenge adr for that ip, send the
/// challengeResponse to it
pub(crate) unsafe fn SV_AuthorizeIpPacket(st: &mut ServerState, from: netadr_t) {
    let mut ret = [0 as c_char; 1024];
    let svs = &mut st.svs;

    if NET_CompareBaseAdr(from, svs.authorizeAddress) == 0 {
        com_printf!(c!("SV_AuthorizeIpPacket: not from authorize server\n"));
        return;
    }

    let challenge = atoi(Cmd_Argv(1));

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

    if Q_stricmp(s, c!("demo")) == 0 {
        if Cvar_VariableValue(c!("fs_restrict")) != 0.0 {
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
        svs.challenges[i] = std::mem::zeroed();
        return;
    }
    if Q_stricmp(s, c!("accept")) == 0 {
        net_out_of_band_print!(
            NS_SERVER,
            svs.challenges[i].adr,
            c!("challengeResponse %i"),
            svs.challenges[i].challenge
        );
        return;
    }
    if Q_stricmp(s, c!("unknown")) == 0 {
        if r.is_null() {
            net_out_of_band_print!(NS_SERVER, svs.challenges[i].adr, c!("print\nAwaiting CD key authorization\n"));
        } else {
            snprintf(ret.as_mut_ptr(), ret.len(), c!("print\n%s\n"), r);
            oob_print_as_format(svs.challenges[i].adr, ret.as_ptr());
        }
        // clear the challenge record so it won't timeout and let them through
        svs.challenges[i] = std::mem::zeroed();
        return;
    }

    // authorization failed
    if r.is_null() {
        net_out_of_band_print!(NS_SERVER, svs.challenges[i].adr, c!("print\nSomeone is using this CD Key\n"));
    } else {
        snprintf(ret.as_mut_ptr(), ret.len(), c!("print\n%s\n"), r);
        oob_print_as_format(svs.challenges[i].adr, ret.as_ptr());
    }

    // clear the challenge record so it won't timeout and let them through
    svs.challenges[i] = std::mem::zeroed();
}

/// A "connect" OOB command has been received
pub(crate) unsafe fn SV_DirectConnect(from: netadr_t) -> ComResult<()> {
    let mut userinfo = [0 as c_char; MAX_INFO_STRING as usize];
    let ui = userinfo.as_mut_ptr();
    let mut i: c_int;
    let mut count: c_int;

    com_dprintf!(c!("SVC_DirectConnect ()\n"));

    Q_strncpyz(ui, Cmd_Argv(1), MAX_INFO_STRING);

    let version = atoi(Info_ValueForKey(ui, c!("protocol")));
    if version != PROTOCOL_VERSION {
        net_out_of_band_print!(NS_SERVER, from, c!("print\nServer uses protocol version %i.\n"), PROTOCOL_VERSION);
        com_dprintf!(c!("    rejected connect from version %i\n"), version);
        return Ok(());
    }

    let challenge = atoi(Info_ValueForKey(ui, c!("challenge")));
    let qport = atoi(Info_ValueForKey(ui, c!("qport")));

    let st = state();
    let svs = &mut st.svs;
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
                com_dprintf!(c!("%s:reconnect rejected : too soon\n"), NET_AdrToString(from));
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
        Info_SetValueForKey(ui, c!("ip"), NET_AdrToString(from));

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
        Info_SetValueForKey(ui, c!("ip"), c!("localhost"));
    }

    // if there is already a slot for this ip, reuse it
    let mut newcl = None;
    for (i, cl) in svs.clients.iter().enumerate().take(maxclients.max(0) as usize) {
        if same(cl) {
            com_printf!(c!("%s:reconnect\n"), NET_AdrToString(from));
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
            let password = Info_ValueForKey(ui, c!("password"));
            let startIndex = if strcmp(password, sv_privatePassword.get().string_ptr()) == 0 {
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
                        SV_DropClient(last, c!("only bots on server"))?;
                        // the loop's last cl was this slot (or, with
                        // startIndex past the slots, one past the end)
                        if startIndex < maxclients {
                            let cl = &mut state().svs.clients[last];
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
    let st = state();
    let clientNum = newcl as c_int;
    let ent = SV_GentityNum(&st.sv, clientNum);
    let cl = &mut st.svs.clients[newcl];
    *cl = Client::default(); // *newcl = temp;
    cl.gentity = ent;

    // save the challenge
    cl.challenge = challenge;

    // save the address
    Netchan_Setup(NS_SERVER, &mut cl.netchan, from, qport);
    // init the netchan queue
    cl.netchan_queue_ready = true;

    // save the userinfo
    Q_strncpyz(cl.userinfo.as_mut_ptr(), ui, MAX_INFO_STRING);

    // get the game a chance to reject this connection or modify the userinfo
    let gvm = st.gvm;
    let denied = {
        let r = vm_call(gvm, GAME_CLIENT_CONNECT as c_int, &[clientNum, 1 as c_int, 0 as c_int])?;
        (*gvm).explicit_arg_string(r)?
    }; // firstTime = qtrue
    if !denied.is_null() {
        // we can't just use VM_ArgPtr, because that is only valid inside a VM_Call
        net_out_of_band_print!(NS_SERVER, from, c!("print\n%s\n"), denied);
        com_dprintf!(c!("Game rejected a connection: %s.\n"), denied);
        return Ok(());
    }

    let st = state();
    let time = st.svs.time;
    let cl = &mut st.svs.clients[newcl];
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
    for cl in st.svs.clients.iter().take(maxclients.max(0) as usize) {
        if cl.state >= CS_CONNECTED {
            count += 1;
        }
    }
    if count == 1 || count == maxclients {
        SV_Heartbeat_f()?;
    }
    Ok(())
}

/// Called when the player is totally leaving the server, either willingly
/// or unwillingly.  This is NOT called if the entire server is quiting
/// or crashing -- SV_FinalMessage() will handle that
pub(crate) unsafe fn SV_DropClient(drop: usize, reason: *const c_char) -> ComResult<()> {
    let st = state();
    let svs = &mut st.svs;
    let cl = &mut svs.clients[drop];
    if cl.state == CS_ZOMBIE {
        return Ok(()); // already dropped
    }

    if cl.gentity.is_null() || ((*cl.gentity).r.svFlags & SVF_BOT) == 0 {
        // see if we already have a challenge for this ip
        let adr = cl.netchan.remoteAddress;
        for challenge in svs.challenges.iter_mut() {
            if NET_CompareAdr(adr, challenge.adr) != 0 {
                challenge.connected = 0;
                break;
            }
        }
    }

    // Kill any download
    let cl = &mut svs.clients[drop];
    SV_CloseDownload(cl)?;

    // tell everyone why they got dropped
    SV_SendServerCommand!(None, c!("print \"%s^7 %s\n\""), cl.name.as_ptr(), reason)?;

    let st = state();
    let cl = &mut st.svs.clients[drop];
    com_dprintf!(c!("Going to CS_ZOMBIE for %s\n"), cl.name.as_ptr());
    cl.state = CS_ZOMBIE; // become free in a few seconds

    if cl.download != 0 {
        FS_FCloseFile(cl.download)?;
        cl.download = 0;
    }

    // call the prog function for removing a client
    // this will remove the body, among other things
    vm_call(st.gvm, GAME_CLIENT_DISCONNECT as c_int, &[drop as c_int])?;

    // add the disconnect command
    SV_SendServerCommand!(Some(drop), c!("disconnect \"%s\""), reason)?;

    if state().svs.clients[drop].netchan.remoteAddress.type_ == NA_BOT {
        SV_BotFreeClient(drop as c_int)?;
    }

    // nuke user info
    SV_SetUserinfo(drop as c_int, c!(""))?;

    // if this was the last client on the server, send a heartbeat
    // to the master so it is known the server is empty
    // send a heartbeat now so the master will get up to date info
    // if there is already a slot for this ip, reuse it
    let st = state();
    let mut i = 0;
    while i < sv_maxclients.get().integer() {
        if st.svs.clients[i as usize].state >= CS_CONNECTED {
            break;
        }
        i += 1;
    }
    if i == sv_maxclients.get().integer() {
        SV_Heartbeat_f()?;
    }
    Ok(())
}

/// Sends the first message from the server to a connected client.
/// This will be sent on the initial connection and upon each new map load.
///
/// It will be resent if the client acknowledges a later message but has
/// the wrong gamestate.
pub(crate) unsafe fn SV_SendClientGameState(st: &mut ServerState, cl: usize) -> ComResult<()> {
    let nullstate: entityState_t = std::mem::zeroed();
    let mut msg: msg_t = std::mem::zeroed();
    // zeroed for each gamestate: a message ending on a byte boundary sends
    // one byte nothing wrote (MSG_WriteBits' cursize is (bit >> 3) + 1),
    // which in the C was whatever the stack held
    let mut msgBuffer = [0u8; MAX_MSGLEN as usize];

    let ServerState { svs, sv, .. } = st;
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

    MSG_Init(&mut msg, msgBuffer.as_mut_ptr(), MAX_MSGLEN);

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
        let cs = sv.configstring(start as usize);
        if !cs.is_empty() {
            MSG_WriteByte(&mut msg, svc_configstring as c_int)?;
            MSG_WriteShort(&mut msg, start)?;
            MSG_WriteBigString(&mut msg, cs)?;
        }
    }

    // write the baselines
    for e in &sv.svEntities {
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
    MSG_WriteLong(&mut msg, sv.checksumFeed)?;

    // deliver this to the client
    SV_SendMessageToClient(&mut msg, svs.time, client)?;
    Ok(())
}

pub(crate) unsafe fn SV_ClientEnterWorld(cl: usize, cmd: &usercmd_t) -> ComResult<()> {
    let st = state();
    let time = st.svs.time;
    let clientNum = cl as c_int;
    let ent = SV_GentityNum(&st.sv, clientNum);
    let client = &mut st.svs.clients[cl];
    com_dprintf!(c!("Going from CS_PRIMED to CS_ACTIVE for %s\n"), client.name.as_ptr());
    client.state = CS_ACTIVE;

    // set up the entity for the client
    (*ent).s.number = clientNum;
    client.gentity = ent;

    client.deltaMessage = -1;
    client.nextSnapshotTime = time; // generate a snapshot immediately
    client.lastUsercmd = *cmd;

    // call the game begin function
    vm_call(st.gvm, GAME_CLIENT_BEGIN as c_int, &[clientNum])?;
    Ok(())
}

/*
============================================================

CLIENT COMMAND EXECUTION

============================================================
*/

/// clear/free any download vars
pub(crate) unsafe fn SV_CloseDownload(cl: &mut client_t) -> ComResult<()> {
    // EOF
    if cl.download != 0 {
        FS_FCloseFile(cl.download)?;
    }
    cl.download = 0;
    cl.downloadName[0] = 0;

    // Free the temporary buffer space
    for b in cl.downloadBlocks.iter_mut() {
        if !b.is_null() {
            Z_Free(*b as *mut c_void)?;
            *b = null_mut();
        }
    }
    Ok(())
}

/// Abort a download if in progress
pub(crate) unsafe fn SV_StopDownload_f(cl: usize) -> ComResult<()> {
    let client = &mut state().svs.clients[cl];
    if client.downloadName[0] != 0 {
        com_dprintf!(c!("clientDownload: %d : file \"%s\" aborted\n"), cl as c_int, client.downloadName.as_ptr());
    }

    SV_CloseDownload(client)?;
    Ok(())
}

/// Downloads are finished
pub(crate) unsafe fn SV_DoneDownload_f(cl: usize) -> ComResult<()> {
    let st = state();
    com_dprintf!(c!("clientDownload: %s Done\n"), st.svs.clients[cl].name.as_ptr());
    // resend the game state to update any clients that entered during the download
    SV_SendClientGameState(st, cl)?;
    Ok(())
}

/// The argument will be the last acknowledged block from the client, it should be
/// the same as cl->downloadClientBlock
pub(crate) unsafe fn SV_NextDownload_f(cl: usize) -> ComResult<()> {
    let block = atoi(Cmd_Argv(1));
    let st = state();
    let time = st.svs.time;
    let client = &mut st.svs.clients[cl];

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
    SV_DropClient(cl, c!("broken download"))?;
    Ok(())
}

pub(crate) unsafe fn SV_BeginDownload_f(cl: usize) -> ComResult<()> {
    let client = &mut state().svs.clients[cl];
    // Kill any existing download
    SV_CloseDownload(client)?;

    // cl->downloadName is non-zero now, SV_WriteDownloadToClient will see this and open
    // the file itself
    Q_strncpyz(client.downloadName.as_mut_ptr(), Cmd_Argv(1), MAX_QPATH);
    Ok(())
}

/// Whether name is a .pk3 the server references (FS_ReferencedPakNames, the
/// list it sent the client). Nothing else may be downloaded: the name comes
/// from the client, and FS_SV_FOpenFileRead opens any file under the home or
/// base path, ".." included (CVE-2006-2082, fixed in 1.32c).
pub unsafe fn SV_IsDownloadablePak(name: *const c_char) -> c_int {
    let mut pakName = [0 as c_char; MAX_QPATH as usize];
    let mut refName = [0 as c_char; MAX_QPATH as usize];

    let len = strlen(name) as c_int;
    if len <= 4 || len as usize >= pakName.len() || Q_stricmp(name.offset((len - 4) as isize), c!(".pk3")) != 0 {
        return 0;
    }
    if !strstr(name, c!("..")).is_null()
        || !strchr(name, b':' as c_int).is_null()
        || !strchr(name, b'\\' as c_int).is_null()
    {
        return 0;
    }
    Q_strncpyz(pakName.as_mut_ptr(), name, len - 4 + 1); // without ".pk3"

    let mut r#ref = FS_ReferencedPakNames();
    while *r#ref != 0 {
        while *r#ref == b' ' as c_char {
            r#ref = r#ref.add(1);
        }
        let mut i: c_int = 0;
        while *r#ref.offset(i as isize) != 0 && *r#ref.offset(i as isize) != b' ' as c_char {
            i += 1;
        }
        if i > 0 && (i as usize) < refName.len() {
            Q_strncpyz(refName.as_mut_ptr(), r#ref, i + 1);
            if FS_FilenameCompare(refName.as_ptr(), pakName.as_ptr()) == 0 {
                return 1;
            }
        }
        r#ref = r#ref.offset(i as isize);
    }
    0
}

/// Check to see if the client wants a file, open it if needed and start pumping the client
/// Fill up msg with data
pub(crate) unsafe fn SV_WriteDownloadToClient(
    time: c_int,
    clientNum: c_int,
    cl: &mut client_t,
    msg: &mut msg_t,
) -> ComResult<()> {
    let mut errorMessage = [0 as c_char; 1024];
    let mut pakName = [0 as c_char; MAX_QPATH as usize];
    let em = errorMessage.as_mut_ptr();
    let emsize = errorMessage.len() as c_int;

    if cl.downloadName[0] == 0 {
        return Ok(()); // Nothing being downloaded
    }

    if cl.download == 0 {
        // We open the file here

        com_printf!(c!("clientDownload: %d : begining \"%s\"\n"), clientNum, cl.downloadName.as_ptr());

        // FS_idPak compares names without the extension
        Q_strncpyz(pakName.as_mut_ptr(), cl.downloadName.as_ptr(), MAX_QPATH);
        let len = strlen(pakName.as_ptr()) as c_int;
        if len > 4 && Q_stricmp(pakName.as_ptr().offset((len - 4) as isize), c!(".pk3")) == 0 {
            pakName[(len - 4) as usize] = 0;
        }

        let missionPack = FS_idPak(pakName.as_mut_ptr(), c!("missionpack") as *mut c_char);
        let idPack = (missionPack != 0 || FS_idPak(pakName.as_mut_ptr(), c!("baseq3") as *mut c_char) != 0) as c_int;

        let refuse = sv_allowDownload.get().integer() == 0
            || idPack != 0
            || SV_IsDownloadablePak(cl.downloadName.as_ptr()) == 0
            || {
                cl.downloadSize = FS_SV_FOpenFileRead(cl.downloadName.as_ptr(), &mut cl.download)?;
                cl.downloadSize <= 0
            };
        if refuse {
            // cannot auto-download file
            if idPack != 0 {
                com_printf!(
                    c!("clientDownload: %d : \"%s\" cannot download id pk3 files\n"),
                    clientNum,
                    cl.downloadName.as_ptr(),
                );
                if missionPack != 0 {
                    com_sprintf!(
                        em,
                        emsize,
                        c!("Cannot autodownload Team Arena file \"%s\"\nThe Team Arena mission pack can be found in your local game store."),
                        cl.downloadName.as_ptr(),
                    );
                } else {
                    com_sprintf!(em, emsize, c!("Cannot autodownload id pk3 file \"%s\""), cl.downloadName.as_ptr());
                }
            } else if sv_allowDownload.get().integer() == 0 {
                com_printf!(c!("clientDownload: %d : \"%s\" download disabled"), clientNum, cl.downloadName.as_ptr());
                if sv_pure.get().integer() != 0 {
                    com_sprintf!(
                        em,
                        emsize,
                        c!("Could not download \"%s\" because autodownloading is disabled on the server.\n\nYou will need to get this file elsewhere before you can connect to this pure server.\n"),
                        cl.downloadName.as_ptr(),
                    );
                } else {
                    com_sprintf!(
                        em,
                        emsize,
                        c!("Could not download \"%s\" because autodownloading is disabled on the server.\n\nThe server you are connecting to is not a pure server, set autodownload to No in your settings and you might be able to join the game anyway.\n"),
                        cl.downloadName.as_ptr(),
                    );
                }
            } else if SV_IsDownloadablePak(cl.downloadName.as_ptr()) == 0 {
                com_printf!(
                    c!("clientDownload: %d : \"%s\" is not a referenced pk3, refused\n"),
                    clientNum,
                    cl.downloadName.as_ptr(),
                );
                com_sprintf!(
                    em,
                    emsize,
                    c!("File \"%s\" is not a pk3 this server uses; it cannot be downloaded.\n"),
                    cl.downloadName.as_ptr(),
                );
            } else {
                // NOTE TTimo this is NOT supposed to happen unless bug in our filesystem scheme?
                //   if the pk3 is referenced, it must have been found somewhere in the filesystem
                com_printf!(
                    c!("clientDownload: %d : \"%s\" file not found on server\n"),
                    clientNum,
                    cl.downloadName.as_ptr(),
                );
                com_sprintf!(
                    em,
                    emsize,
                    c!("File \"%s\" not found on server for autodownloading.\n"),
                    cl.downloadName.as_ptr(),
                );
            }
            MSG_WriteByte(msg, svc_download as c_int)?;
            MSG_WriteShort(msg, 0)?; // client is expecting block zero
            MSG_WriteLong(msg, -1)?; // illegal file size
            MSG_WriteString(msg, CStr::from_ptr(em))?;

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

        if cl.downloadBlocks[curindex].is_null() {
            cl.downloadBlocks[curindex] = Z_Malloc(MAX_DOWNLOAD_BLKSIZE)? as *mut u8;
        }

        cl.downloadBlockSize[curindex] =
            FS_Read(cl.downloadBlocks[curindex] as *mut c_void, MAX_DOWNLOAD_BLKSIZE, cl.download)?;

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
            Cvar_Set(c!("sv_MaxRate"), c!("1000"))?;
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
            MSG_WriteData(
                msg,
                std::slice::from_raw_parts(cl.downloadBlocks[curindex], cl.downloadBlockSize[curindex] as usize),
            )?;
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
pub(crate) unsafe fn SV_Disconnect_f(cl: usize) -> ComResult<()> {
    SV_DropClient(cl, c!("disconnected"))?;
    Ok(())
}

/// If we are pure, disconnect the client if they do no meet the following conditions:
///
/// 1. the first two checksums match our view of cgame and ui
/// 2. there are no any additional checksums that we do not have
///
/// This routine would be a bit simpler with a goto but i abstained
pub(crate) unsafe fn SV_VerifyPaks_f(cl: usize) -> ComResult<()> {
    let mut nChkSum1: c_int;
    let mut nChkSum2: c_int;
    let mut nClientPaks: c_int;
    let mut nServerPaks: c_int;
    let mut nCurArg: c_int;
    let mut pArg: *const c_char;
    let mut bGood: bool;
    let mut nClientChkSum = [0 as c_int; 1024];
    let mut nServerChkSum = [0 as c_int; 1024];
    let client_sums = nClientChkSum.as_mut_ptr();
    let server_sums = nServerChkSum.as_mut_ptr();
    let st = state();

    // if we are pure, we "expect" the client to load certain things from
    // certain pk3 files, namely we want the client to have loaded the
    // ui and cgame that we think should be loaded based on the pure setting
    //
    if sv_pure.get().integer() != 0 {
        nChkSum1 = 0;
        nChkSum2 = 0;
        // we run the game, so determine which cgame and ui the client "should" be running
        bGood = FS_FileIsInPAK(c!("vm/cgame.qvm"), &mut nChkSum1)? == 1;
        if bGood {
            bGood = FS_FileIsInPAK(c!("vm/ui.qvm"), &mut nChkSum2)? == 1;
        }

        nClientPaks = Cmd_Argc();

        // start at arg 2 ( skip serverId cl_paks )
        nCurArg = 1;

        pArg = Cmd_Argv(nCurArg);
        nCurArg += 1;
        if pArg.is_null() {
            bGood = false;
        } else {
            // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=475
            // we may get incoming cp sequences from a previous checksumFeed, which we need to ignore
            // since serverId is a frame count, it always goes up
            if atoi(pArg) < st.sv.checksumFeedServerId {
                com_dprintf!(c!("ignoring outdated cp command from client %s\n"), st.svs.clients[cl].name.as_ptr());
                return Ok(());
            }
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
            if pArg.is_null() || *pArg == b'@' as c_char || atoi(pArg) != nChkSum1 {
                bGood = false;
                break;
            }
            // verify the second to be the ui checksum
            pArg = Cmd_Argv(nCurArg);
            nCurArg += 1;
            if pArg.is_null() || *pArg == b'@' as c_char || atoi(pArg) != nChkSum2 {
                bGood = false;
                break;
            }
            // should be sitting at the delimeter now
            pArg = Cmd_Argv(nCurArg);
            nCurArg += 1;
            if *pArg != b'@' as c_char {
                bGood = false;
                break;
            }
            // store checksums since tokenization is not re-entrant
            let mut i: c_int = 0;
            while nCurArg < nClientPaks {
                *client_sums.offset(i as isize) = atoi(Cmd_Argv(nCurArg));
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
                    if *client_sums.offset(i as isize) == *client_sums.offset(j as isize) {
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
            Cmd_TokenizeString(pPaks);
            nServerPaks = Cmd_Argc();
            if nServerPaks > 1024 {
                nServerPaks = 1024;
            }

            for i in 0..nServerPaks {
                *server_sums.offset(i as isize) = atoi(Cmd_Argv(i));
            }

            // check if the client has provided any pure checksums of pk3 files not loaded by the server
            for i in 0..nClientPaks {
                let mut j = 0;
                while j < nServerPaks {
                    if *client_sums.offset(i as isize) == *server_sums.offset(j as isize) {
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
            nChkSum1 = st.sv.checksumFeed;
            for i in 0..nClientPaks {
                nChkSum1 ^= *client_sums.offset(i as isize);
            }
            nChkSum1 ^= nClientPaks;
            if nChkSum1 != *client_sums.offset(nClientPaks as isize) {
                bGood = false;
                break;
            }

            // break out
            break;
        }

        let client = &mut st.svs.clients[cl];
        client.gotCP = 1;

        if bGood {
            client.pureAuthentic = 1;
        } else {
            client.pureAuthentic = 0;
            client.nextSnapshotTime = -1;
            client.state = CS_ACTIVE;
            SV_SendClientSnapshot(st, cl)?;
            SV_DropClient(cl, c!("Unpure client detected. Invalid .PK3 files referenced!"))?;
        }
    }
    Ok(())
}

pub(crate) unsafe fn SV_ResetPureClient_f(cl: usize) -> ComResult<()> {
    let client = &mut state().svs.clients[cl];
    client.pureAuthentic = 0;
    client.gotCP = 0;
    Ok(())
}

/// Pull specific info from a newly changed userinfo string
/// into a more C friendly form.
pub(crate) unsafe fn SV_UserinfoChanged(cl: &mut client_t) {
    let ui = cl.userinfo.as_mut_ptr();

    // name for C code
    Q_strncpyz(cl.name.as_mut_ptr(), Info_ValueForKey(ui, c!("name")), MAX_NAME_LENGTH);

    // rate command

    // if the client is on the same subnet as the server and we aren't running an
    // internet public server, assume they don't need a rate choke
    if Sys_IsLANAddress(cl.netchan.remoteAddress) != 0
        && com_dedicated.get().integer() != 2
        && sv_lanForceRate.get().integer() == 1
    {
        cl.rate = 99999; // lans should not rate limit
    } else {
        let val = Info_ValueForKey(ui, c!("rate"));
        if strlen(val) != 0 {
            let i = atoi(val);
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
    let val = Info_ValueForKey(ui, c!("handicap"));
    if strlen(val) != 0 {
        let i = atoi(val);
        if i <= 0 || i > 100 || strlen(val) > 4 {
            Info_SetValueForKey(ui, c!("handicap"), c!("100"));
        }
    }

    // snaps command
    let val = Info_ValueForKey(ui, c!("snaps"));
    if strlen(val) != 0 {
        let mut i = atoi(val);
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
    let val = Info_ValueForKey(ui, c!("ip"));
    if *val == 0 {
        //Com_DPrintf("Maintain IP in userinfo for '%s'\n", cl->name);
        if NET_IsLocalAddress(cl.netchan.remoteAddress) == 0 {
            Info_SetValueForKey(ui, c!("ip"), NET_AdrToString(cl.netchan.remoteAddress));
        } else {
            // force the "ip" info key to "localhost" for local clients
            Info_SetValueForKey(ui, c!("ip"), c!("localhost"));
        }
    }
}

pub(crate) unsafe fn SV_UpdateUserinfo_f(cl: usize) -> ComResult<()> {
    let st = state();
    let client = &mut st.svs.clients[cl];
    Q_strncpyz(client.userinfo.as_mut_ptr(), Cmd_Argv(1), MAX_INFO_STRING);

    SV_UserinfoChanged(client);
    // call prog code to allow overrides
    vm_call(st.gvm, GAME_CLIENT_USERINFO_CHANGED as c_int, &[cl as c_int])?;
    Ok(())
}

pub struct ucmd_t {
    pub name: *const c_char,
    pub func: unsafe fn(usize) -> ComResult<()>,
}

pub(crate) static ucmds: [ucmd_t; 8] = [
    ucmd_t { name: c!("userinfo"), func: SV_UpdateUserinfo_f },
    ucmd_t { name: c!("disconnect"), func: SV_Disconnect_f },
    ucmd_t { name: c!("cp"), func: SV_VerifyPaks_f },
    ucmd_t { name: c!("vdr"), func: SV_ResetPureClient_f },
    ucmd_t { name: c!("download"), func: sv_begin_download },
    ucmd_t { name: c!("nextdl"), func: sv_next_download },
    ucmd_t { name: c!("stopdl"), func: sv_stop_download },
    ucmd_t { name: c!("donedl"), func: sv_done_download },
];

unsafe fn sv_begin_download(cl: usize) -> ComResult<()> {
    SV_BeginDownload_f(cl)?;
    Ok(())
}
unsafe fn sv_next_download(cl: usize) -> ComResult<()> {
    SV_NextDownload_f(cl)?;
    Ok(())
}
unsafe fn sv_stop_download(cl: usize) -> ComResult<()> {
    SV_StopDownload_f(cl)?;
    Ok(())
}
unsafe fn sv_done_download(cl: usize) -> ComResult<()> {
    SV_DoneDownload_f(cl)?;
    Ok(())
}

unsafe impl Sync for ucmd_t {}

/// Also called by bot code
pub(crate) unsafe fn SV_ExecuteClientCommand(cl: usize, s: *const c_char, clientOK: c_int) -> ComResult<()> {
    let mut bProcessed = false;
    let mut found = false;

    Cmd_TokenizeString(s);

    // see if it is a server level command
    for u in ucmds.iter() {
        if strcmp(Cmd_Argv(0), u.name) == 0 {
            (u.func)(cl)?;
            bProcessed = true;
            found = true;
            break;
        }
    }

    let st = state();
    if clientOK != 0 {
        // pass unknown strings to the game
        if !found && st.sv.state == SvState::Game {
            vm_call(st.gvm, GAME_CLIENT_COMMAND as c_int, &[cl as c_int])?;
        }
    } else if !bProcessed {
        com_dprintf!(c!("client text ignored for %s: %s\n"), st.svs.clients[cl].name.as_ptr(), Cmd_Argv(0));
    }
    Ok(())
}

pub(crate) unsafe fn SV_ClientCommand(cl: usize, msg: &mut msg_t) -> ComResult<c_int> {
    let mut clientOk = 1;

    let seq = MSG_ReadLong(msg)?;
    let s = MSG_ReadString(msg)?;

    let st = state();
    let time = st.svs.time;
    let client = &mut st.svs.clients[cl];

    // see if we have already executed it
    if client.lastClientCommand >= seq {
        return Ok(1);
    }

    com_dprintf!(c!("clientCommand: %s : %i : %s\n"), client.name.as_ptr(), seq, s);

    // drop the connection if we have somehow lost commands
    if seq > client.lastClientCommand.wrapping_add(1) {
        com_printf!(
            c!("Client %s lost %i clientCommands\n"),
            client.name.as_ptr(),
            seq.wrapping_sub(client.lastClientCommand).wrapping_add(1),
        );
        SV_DropClient(cl, c!("Lost reliable commands"))?;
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

    SV_ExecuteClientCommand(cl, s, clientOk)?;

    let client = &mut state().svs.clients[cl];
    client.lastClientCommand = seq;
    com_sprintf!(client.lastClientCommandString.as_mut_ptr(), MAX_STRING_CHARS, c!("%s"), s);

    Ok(1) // continue procesing
}

//==================================================================================

/// Also called by bot code
pub(crate) unsafe fn SV_ClientThink(cl: usize, cmd: *const usercmd_t) -> ComResult<()> {
    let st = state();
    let client = &mut st.svs.clients[cl];
    client.lastUsercmd = *cmd;

    if client.state != CS_ACTIVE {
        return Ok(()); // may have been kicked during the last usercmd
    }

    vm_call(st.gvm, GAME_CLIENT_THINK as c_int, &[cl as c_int])?;
    Ok(())
}

/// The message usually contains all the movement commands
/// that were in the last three packets, so that the information
/// in dropped packets can be recovered.
///
/// On very fast clients, there may be multiple usercmd packed into
/// each of the backup packets.
pub(crate) unsafe fn SV_UserMove(cl: usize, msg: &mut msg_t, delta: c_int) -> ComResult<()> {
    let nullcmd: usercmd_t = std::mem::zeroed();
    let mut cmds: [usercmd_t; MAX_PACKET_USERCMDS as usize] = std::mem::zeroed();

    let st = state();
    let time = st.svs.time;
    let client = &mut st.svs.clients[cl];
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
    let mut key = st.sv.checksumFeed;
    // also use the message acknowledge
    key ^= client.messageAcknowledge;
    // also use the last acknowledged server command in the key
    let ack = (client.reliableAcknowledge & (MAX_RELIABLE_COMMANDS - 1)) as usize;
    key ^= Com_HashKey(client.reliableCommands[ack].as_mut_ptr(), 32);

    let mut oldcmd = &nullcmd;
    for cmd in cmds.iter_mut().take(cmdCount as usize) {
        MSG_ReadDeltaUsercmdKey(msg, key, oldcmd, cmd)?;
        oldcmd = cmd;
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
            SV_SendClientGameState(st, cl)?;
        }
        return Ok(());
    }

    // if this is the first usercmd we have received
    // this gamestate, put the client into the world
    if client.state == CS_PRIMED {
        SV_ClientEnterWorld(cl, &cmds[0])?;
        // the moves can be processed normaly
    }

    // a bad cp command was sent, drop the client
    let client = &state().svs.clients[cl];
    if sv_pure.get().integer() != 0 && client.pureAuthentic == 0 {
        SV_DropClient(cl, c!("Cannot validate pure client!"))?;
        return Ok(());
    }

    if client.state != CS_ACTIVE {
        state().svs.clients[cl].deltaMessage = -1;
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
        if cmds[i].serverTime <= state().svs.clients[cl].lastUsercmd.serverTime {
            continue;
        }
        SV_ClientThink(cl, &cmds[i])?;
    }
    Ok(())
}

/*
===========================================================================

USER CMD EXECUTION

===========================================================================
*/

/// Parse a client packet
pub(crate) unsafe fn SV_ExecuteClientMessage(cl: usize, msg: &mut msg_t) -> ComResult<()> {
    let mut c: c_int;

    MSG_Bitstream(msg);

    let st = state();
    let client = &mut st.svs.clients[cl];
    let serverId = MSG_ReadLong(msg)?;
    client.messageAcknowledge = MSG_ReadLong(msg)?;

    if client.messageAcknowledge < 0 {
        // usually only hackers create messages like this
        // it is more annoying for them to let them hanging
        #[cfg(debug_assertions)]
        SV_DropClient(cl, c!("DEBUG: illegible client message"))?;
        return Ok(());
    }

    client.reliableAcknowledge = MSG_ReadLong(msg)?;

    // NOTE: when the client message is fux0red the acknowledgement numbers
    // can be out of range, this could cause the server to send thousands of server
    // commands which the server thinks are not yet acknowledged in SV_UpdateServerCommandsToClient
    if client.reliableAcknowledge < client.reliableSequence.wrapping_sub(MAX_RELIABLE_COMMANDS) {
        // usually only hackers create messages like this
        // it is more annoying for them to let them hanging
        #[cfg(debug_assertions)]
        SV_DropClient(cl, c!("DEBUG: illegible client message"))?;
        let client = &mut state().svs.clients[cl];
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
    if serverId != st.sv.serverId
        && client.downloadName[0] == 0
        && strstr(client.lastClientCommandString.as_ptr(), c!("nextdl")).is_null()
    {
        if serverId >= st.sv.restartedServerId && serverId < st.sv.serverId {
            // TTimo - use a comparison here to catch multiple map_restart
            // they just haven't caught the map_restart yet
            com_dprintf!(c!("%s : ignoring pre map_restart / outdated client message\n"), client.name.as_ptr());
            return Ok(());
        }
        // if we can tell that the client has dropped the last
        // gamestate we sent them, resend it
        if client.messageAcknowledge > client.gamestateMessageNum {
            com_dprintf!(c!("%s : dropped gamestate, resending\n"), client.name.as_ptr());
            SV_SendClientGameState(st, cl)?;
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
        if SV_ClientCommand(cl, msg)? == 0 {
            return Ok(()); // we couldn't execute it because of the flood protection
        }
        if state().svs.clients[cl].state == CS_ZOMBIE {
            return Ok(()); // disconnect command
        }
    }

    // read the usercmd_t
    if c == clc_move as c_int {
        SV_UserMove(cl, msg, 1)?;
    } else if c == clc_moveNoDelta as c_int {
        SV_UserMove(cl, msg, 0)?;
    } else if c != clc_EOF as c_int {
        com_printf!(c!("WARNING: bad command byte for client %i\n"), cl as c_int);
    }
    //	if ( msg->readcount != msg->cursize ) {
    //		Com_Printf( "WARNING: Junk at end of packet for client %i\n", cl - svs.clients );
    //	}
    Ok(())
}
