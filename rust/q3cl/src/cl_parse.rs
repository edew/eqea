//! cl_parse.c: parses a message received from the server (gamestates,
//! snapshots and their delta-coded entities, server commands, download
//! blocks).
//!
//! Ported line for line. The C's Com_Error drops (bad configstring or
//! baseline numbers, an overflowing gamestate, a bad command byte, reading
//! past the end of the message) are kept.
//!
//! Found in the C (bounds the port stops at; the message is the server's,
//! so none of these may be trusted):
//! - CL_ParseSnapshot reads the areamask length as a byte (0..255) and
//!   MSG_ReadData's that many bytes into `newSnap.areamask`, which is
//!   MAX_MAP_AREA_BYTES (32) long: past 32 the C writes over the fields
//!   after it in `newSnap` (cmdNum, then the player state, which is
//!   rewritten afterwards, so cmdNum keeps the stray bytes). The port
//!   stores the first 32 bytes and reads the rest from the message without
//!   storing them, so the message is read exactly as far as by the C.
//! - CL_ParseDownload reads the block size as a short (up to 32767) and
//!   MSG_ReadData's that many bytes into `data[MAX_MSGLEN]` (16384) on the
//!   stack, then FS_Write's `size` bytes of it. The port stores the first
//!   MAX_MSGLEN bytes, reads the rest from the message without storing
//!   them, and writes at most MAX_MSGLEN bytes; downloadCount still adds
//!   the whole size, as in the C.
//! - CL_ParseDownload passes the server's error string to Com_Error as
//!   the format: `%` in it would read arguments that are not there. The
//!   port passes it as a "%s" argument.
//! - CL_ParseServerMessage, with cl_shownet >= 2, indexes svc_strings with
//!   the command byte, which is -1 when the message is read past its end:
//!   svc_strings[-1] is read. The port treats a command outside 0..255 as
//!   having no name ("BAD CMD"), then fails in the switch as the C does.
//! - CL_ParseSnapshot's `newSnap.messageNum - oldMessageNum` can overflow
//!   for message numbers far apart; the port wraps (as the x86 code does).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C is
//! Copyright (C) 1999-2005 Id Software, Inc.

use crate::cl_main::{client, Client, CLIENT};
use q3shared::com_err;
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_void};

use crate::cl_console::Con_Close;
use crate::cl_input::CL_WritePacket;
use crate::cl_main::{cl_shownet, CL_AddReliableCommand, CL_ClearState, CL_InitDownloads, CL_NextDownload};
use crate::shared::*;

const fn svc_names() -> [Option<&'static std::ffi::CStr>; 256] {
    let mut a: [Option<&'static std::ffi::CStr>; 256] = [None; 256];
    a[0] = Some(c"svc_bad");

    a[1] = Some(c"svc_nop");
    a[2] = Some(c"svc_gamestate");
    a[3] = Some(c"svc_configstring");
    a[4] = Some(c"svc_baseline");
    a[5] = Some(c"svc_serverCommand");
    a[6] = Some(c"svc_download");
    a[7] = Some(c"svc_snapshot");
    a
}

pub static svc_strings: [Option<&std::ffi::CStr>; 256] = svc_names();

pub unsafe fn SHOWNET(msg: &mut msg_t, s: *mut c_char) {
    if cl_shownet.get().integer() >= 2 {
        com_printf!(c!("%3i:%s\n"), (*msg).readcount - 1, s);
    }
}

/*
=========================================================================

MESSAGE PARSING

=========================================================================
*/

/*
==================
CL_DeltaEntity

Parses deltas from the given base and adds the resulting entity
to the current frame
==================
*/
pub unsafe fn CL_DeltaEntity(
    msg: &mut msg_t,
    frame: *mut clSnapshot_t,
    newnum: c_int,
    old: *mut entityState_t,
    unchanged: qboolean,
) -> ComResult<()> {
    delta_entity(CLIENT.get(), msg, frame, newnum, old, unchanged)
}

pub unsafe fn delta_entity(
    ctx: &mut Client,
    msg: &mut msg_t,
    frame: *mut clSnapshot_t,
    newnum: c_int,
    old: *mut entityState_t,
    unchanged: qboolean,
) -> ComResult<()> {
    let state: *mut entityState_t;

    // save the parsed entity state into the big circular buffer so
    // it can be used as the source for a later delta
    state = addr_of_mut!(ctx.cl.parseEntities[(ctx.cl.parseEntitiesNum & (MAX_PARSE_ENTITIES - 1)) as usize]);

    if unchanged != 0 {
        *state = *old;
    } else {
        // a copy: `old` may be the slot being written
        let from = *old;
        MSG_ReadDeltaEntity(msg, &from, &mut *state, newnum)?;
    }

    if (*state).number == (MAX_GENTITIES - 1) {
        return Ok(()); // entity was delta removed
    }
    ctx.cl.parseEntitiesNum = ctx.cl.parseEntitiesNum.wrapping_add(1);
    (*frame).numEntities += 1;
    Ok(())
}

/// The C's "next entity of the old frame" step, repeated four times in
/// CL_ParsePacketEntities: past the last one oldnum is 99999.
#[inline]
unsafe fn next_old(oldframe: *mut clSnapshot_t, oldindex: c_int, oldstate: &mut *mut entityState_t) -> c_int {
    next_old_in(CLIENT.get(), oldframe, oldindex, oldstate)
}

unsafe fn next_old_in(
    ctx: &mut Client,
    oldframe: *mut clSnapshot_t,
    oldindex: c_int,
    oldstate: &mut *mut entityState_t,
) -> c_int {
    if oldindex >= (*oldframe).numEntities {
        99999
    } else {
        *oldstate = addr_of_mut!(
            ctx.cl.parseEntities
                [((*oldframe).parseEntitiesNum.wrapping_add(oldindex) & (MAX_PARSE_ENTITIES - 1)) as usize]
        );
        (**oldstate).number
    }
}

/*
==================
CL_ParsePacketEntities

==================
*/
pub unsafe fn CL_ParsePacketEntities(
    msg: &mut msg_t,
    oldframe: *mut clSnapshot_t,
    newframe: *mut clSnapshot_t,
) -> ComResult<()> {
    let mut newnum: c_int;
    let mut oldstate: *mut entityState_t;
    let mut oldindex: c_int;
    let mut oldnum: c_int;

    (*newframe).parseEntitiesNum = client!().cl.parseEntitiesNum;
    (*newframe).numEntities = 0;

    // delta from the entities present in oldframe
    oldindex = 0;
    oldstate = null_mut();
    if oldframe.is_null() {
        oldnum = 99999;
    } else {
        oldnum = next_old(oldframe, oldindex, &mut oldstate);
    }

    loop {
        // read the entity index number
        newnum = MSG_ReadBits(msg, GENTITYNUM_BITS)?;

        if newnum == (MAX_GENTITIES - 1) {
            break;
        }

        if (*msg).readcount > (*msg).cursize {
            return com_err!(ERR_DROP as c_int, c!("CL_ParsePacketEntities: end of message"));
        }

        while oldnum < newnum {
            // one or more entities from the old packet are unchanged
            if cl_shownet.get().integer() == 3 {
                com_printf!(c!("%3i:  unchanged: %i\n"), (*msg).readcount, oldnum);
            }
            CL_DeltaEntity(msg, newframe, oldnum, oldstate, 1)?;

            oldindex += 1;

            oldnum = next_old(oldframe, oldindex, &mut oldstate);
        }
        if oldnum == newnum {
            // delta from previous state
            if cl_shownet.get().integer() == 3 {
                com_printf!(c!("%3i:  delta: %i\n"), (*msg).readcount, newnum);
            }
            CL_DeltaEntity(msg, newframe, newnum, oldstate, 0)?;

            oldindex += 1;

            oldnum = next_old(oldframe, oldindex, &mut oldstate);
            continue;
        }

        if oldnum > newnum {
            // delta from baseline
            if cl_shownet.get().integer() == 3 {
                com_printf!(c!("%3i:  baseline: %i\n"), (*msg).readcount, newnum);
            }
            CL_DeltaEntity(msg, newframe, newnum, addr_of_mut!(client!().cl.entityBaselines[newnum as usize]), 0)?;
            continue;
        }
    }

    // any remaining entities in the old frame are copied over
    while oldnum != 99999 {
        // one or more entities from the old packet are unchanged
        if cl_shownet.get().integer() == 3 {
            com_printf!(c!("%3i:  unchanged: %i\n"), (*msg).readcount, oldnum);
        }
        CL_DeltaEntity(msg, newframe, oldnum, oldstate, 1)?;

        oldindex += 1;

        oldnum = next_old(oldframe, oldindex, &mut oldstate);
    }
    Ok(())
}

/*
================
CL_ParseSnapshot

If the snapshot is parsed properly, it will be copied to
cl.snap and saved in cl.snapshots[].  If the snapshot is invalid
for any reason, no changes to the state will be made at all.
================
*/
pub unsafe fn CL_ParseSnapshot(msg: &mut msg_t) -> ComResult<()> {
    let len: c_int;
    let old: *mut clSnapshot_t;
    let mut newSnap: clSnapshot_t = std::mem::zeroed();
    let deltaNum: c_int;
    let mut oldMessageNum: c_int;
    let mut packetNum: c_int;

    // get the reliable sequence acknowledge number
    // NOTE: now sent with all server to client messages
    //clc.reliableAcknowledge = MSG_ReadLong( msg )?;

    // read in the new snapshot to a temporary buffer
    // we will only copy to cl.snap if it is valid
    Com_Memset(addr_of_mut!(newSnap) as *mut c_void, 0, std::mem::size_of::<clSnapshot_t>());

    // we will have read any new server commands in this
    // message before we got to svc_snapshot
    newSnap.serverCommandNum = client!().clc.serverCommandSequence;

    newSnap.serverTime = MSG_ReadLong(msg)?;

    newSnap.messageNum = client!().clc.serverMessageSequence;

    deltaNum = MSG_ReadByte(msg)?;
    if deltaNum == 0 {
        newSnap.deltaNum = -1;
    } else {
        newSnap.deltaNum = newSnap.messageNum.wrapping_sub(deltaNum);
    }
    newSnap.snapFlags = MSG_ReadByte(msg)?;

    // If the frame is delta compressed from data that we
    // no longer have available, we must suck up the rest of
    // the frame, but not use it, then ask for a non-compressed
    // message
    if newSnap.deltaNum <= 0 {
        newSnap.valid = 1; // uncompressed frame
        old = null_mut();
        client!().clc.demowaiting = 0; // we can start recording now
    } else {
        old = addr_of_mut!(client!().cl.snapshots[(newSnap.deltaNum & PACKET_MASK) as usize]);
        if (*old).valid == 0 {
            // should never happen
            com_printf!(c!("Delta from invalid frame (not supposed to happen!).\n"));
        } else if (*old).messageNum != newSnap.deltaNum {
            // The frame that the server did the delta from
            // is too old, so we can't reconstruct it properly.
            com_printf!(c!("Delta frame too old.\n"));
        } else if client!().cl.parseEntitiesNum.wrapping_sub((*old).parseEntitiesNum) > MAX_PARSE_ENTITIES - 128 {
            com_printf!(c!("Delta parseEntitiesNum too old.\n"));
        } else {
            newSnap.valid = 1; // valid delta parse
        }
    }

    // read areamask
    len = MSG_ReadByte(msg)?;
    if len <= MAX_MAP_AREA_BYTES {
        MSG_ReadData(msg, &mut newSnap.areamask[..len.max(0) as usize])?;
    } else {
        // the C writes past areamask here (see the module notes)
        MSG_ReadData(msg, &mut newSnap.areamask)?;
        for _ in MAX_MAP_AREA_BYTES..len {
            MSG_ReadByte(msg)?;
        }
    }

    // read playerinfo
    SHOWNET(msg, crate::cs!("playerstate"));
    if !old.is_null() {
        MSG_ReadDeltaPlayerstate(msg, Some(&(*old).ps), &mut newSnap.ps)?;
    } else {
        MSG_ReadDeltaPlayerstate(msg, None, &mut newSnap.ps)?;
    }

    // read packet entities
    SHOWNET(msg, crate::cs!("packet entities"));
    CL_ParsePacketEntities(msg, old, &mut newSnap)?;

    // if not valid, dump the entire thing now that it has
    // been properly read
    if newSnap.valid == 0 {
        return Ok(());
    }

    // clear the valid flags of any snapshots between the last
    // received and this one, so if there was a dropped packet
    // it won't look like something valid to delta from next
    // time we wrap around in the buffer
    oldMessageNum = client!().cl.snap.messageNum.wrapping_add(1);

    if newSnap.messageNum.wrapping_sub(oldMessageNum) >= PACKET_BACKUP {
        oldMessageNum = newSnap.messageNum.wrapping_sub(PACKET_BACKUP - 1);
    }
    while oldMessageNum < newSnap.messageNum {
        client!().cl.snapshots[(oldMessageNum & PACKET_MASK) as usize].valid = 0;
        oldMessageNum += 1;
    }

    // copy to the current good spot
    client!().cl.snap = newSnap;
    client!().cl.snap.ping = 999;
    // calculate ping time
    for i in 0..PACKET_BACKUP {
        packetNum = client!().clc.netchan.outgoingSequence.wrapping_sub(1).wrapping_sub(i) & PACKET_MASK;
        if client!().cl.snap.ps.commandTime >= client!().cl.outPackets[packetNum as usize].p_serverTime {
            client!().cl.snap.ping =
                client!().cls.realtime.wrapping_sub(client!().cl.outPackets[packetNum as usize].p_realtime);
            break;
        }
    }
    // save the frame off in the backup array for later delta comparisons
    client!().cl.snapshots[(client!().cl.snap.messageNum & PACKET_MASK) as usize] = client!().cl.snap;

    if cl_shownet.get().integer() == 3 {
        com_printf!(
            c!("   snapshot:%i  delta:%i  ping:%i\n"),
            client!().cl.snap.messageNum,
            client!().cl.snap.deltaNum,
            client!().cl.snap.ping
        );
    }

    client!().cl.newSnapshots = 1;
    Ok(())
}

//=====================================================================

/*
==================
CL_SystemInfoChanged

The systeminfo configstring has been changed, so parse
new information out of it.  This will happen at every
gamestate, and possibly during gameplay.
==================
*/
pub unsafe fn CL_SystemInfoChanged() -> ComResult<()> {
    let systemInfo: *mut c_char;
    let mut s: *const c_char;
    let mut t: *const c_char;
    let mut key = [0 as c_char; BIG_INFO_KEY as usize];
    let mut value = [0 as c_char; BIG_INFO_VALUE as usize];
    let mut gameSet: qboolean;

    systemInfo = client!()
        .cl
        .gameState
        .stringData
        .as_mut_ptr()
        .offset(client!().cl.gameState.stringOffsets[CS_SYSTEMINFO as usize] as isize);
    // NOTE TTimo:
    // when the serverId changes, any further messages we send to the server will use this new serverId
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=475
    // in some cases, outdated cp commands might get sent with this news serverId
    client!().cl.serverId = atoi(Info_ValueForKey(systemInfo, c!("sv_serverid")));

    // don't set any vars when playing a demo
    if client!().clc.demoplaying != 0 {
        return Ok(());
    }

    s = Info_ValueForKey(systemInfo, c!("sv_cheats"));
    if atoi(s) == 0 {
        Cvar_SetCheatState()?;
    }

    // check pure server string
    s = Info_ValueForKey(systemInfo, c!("sv_paks"));
    t = Info_ValueForKey(systemInfo, c!("sv_pakNames"));
    FS_PureServerSetLoadedPaks(s, t)?;

    s = Info_ValueForKey(systemInfo, c!("sv_referencedPaks"));
    t = Info_ValueForKey(systemInfo, c!("sv_referencedPakNames"));
    FS_PureServerSetReferencedPaks(s, t);

    gameSet = 0;
    // scan through all the variables in the systeminfo and locally set cvars to match
    s = systemInfo;
    while !s.is_null() {
        Info_NextPair(&mut s, key.as_mut_ptr(), value.as_mut_ptr());
        if key[0] == 0 {
            break;
        }
        // ehw!
        if Q_stricmp(key.as_ptr(), c!("fs_game")) == 0 {
            gameSet = 1;
        }

        Cvar_Set(key.as_ptr(), value.as_ptr())?;
    }
    // if game folder should not be set and it is set at the client side
    if gameSet == 0 && *Cvar_VariableString(c!("fs_game")) != 0 {
        Cvar_Set(c!("fs_game"), c!(""))?;
    }
    client!().cl_connectedToPureServer = c_ftoi(Cvar_VariableValue(c!("sv_pure")));
    Ok(())
}

/*
==================
CL_ParseGamestate
==================
*/
pub unsafe fn CL_ParseGamestate(msg: &mut msg_t) -> ComResult<()> {
    let mut i: c_int;
    let mut es: *mut entityState_t;
    let mut newnum: c_int;
    let mut nullstate: entityState_t = std::mem::zeroed();
    let mut cmd: c_int;
    let mut s: *mut c_char;

    Con_Close();

    client!().clc.connectPacketCount = 0;

    // wipe local client state
    CL_ClearState();

    // a gamestate always marks a server command sequence
    client!().clc.serverCommandSequence = MSG_ReadLong(msg)?;

    // parse all the configstrings and baselines
    client!().cl.gameState.dataCount = 1; // leave a 0 at the beginning for uninitialized configstrings
    loop {
        cmd = MSG_ReadByte(msg)?;

        if cmd == svc_EOF as c_int {
            break;
        }

        if cmd == svc_configstring as c_int {
            let len: c_int;

            i = MSG_ReadShort(msg)?;
            if i < 0 || i >= MAX_CONFIGSTRINGS {
                return com_err!(ERR_DROP as c_int, c!("configstring > MAX_CONFIGSTRINGS"));
            }
            s = MSG_ReadBigString(msg)?;
            len = strlen(s) as c_int;

            if len + 1 + client!().cl.gameState.dataCount > MAX_GAMESTATE_CHARS {
                return com_err!(ERR_DROP as c_int, c!("MAX_GAMESTATE_CHARS exceeded"));
            }

            // append it to the gameState string buffer
            client!().cl.gameState.stringOffsets[i as usize] = client!().cl.gameState.dataCount;
            Com_Memcpy(
                client!().cl.gameState.stringData.as_mut_ptr().add(client!().cl.gameState.dataCount as usize)
                    as *mut c_void,
                s as *const c_void,
                (len + 1) as usize,
            );
            client!().cl.gameState.dataCount += len + 1;
        } else if cmd == svc_baseline as c_int {
            newnum = MSG_ReadBits(msg, GENTITYNUM_BITS)?;
            if newnum < 0 || newnum >= MAX_GENTITIES {
                return com_err!(ERR_DROP as c_int, c!("Baseline number out of range: %i"), newnum);
            }
            Com_Memset(addr_of_mut!(nullstate) as *mut c_void, 0, std::mem::size_of::<entityState_t>());
            es = addr_of_mut!(client!().cl.entityBaselines[newnum as usize]);
            MSG_ReadDeltaEntity(msg, &nullstate, &mut *es, newnum)?;
        } else {
            return com_err!(ERR_DROP as c_int, c!("CL_ParseGamestate: bad command byte"));
        }
    }

    client!().clc.clientNum = MSG_ReadLong(msg)?;
    // read the checksum feed
    client!().clc.checksumFeed = MSG_ReadLong(msg)?;

    // parse serverId and other cvars
    CL_SystemInfoChanged()?;

    // reinitialize the filesystem if the game directory has changed
    FS_ConditionalRestart(client!().clc.checksumFeed)?;

    // This used to call CL_StartHunkUsers, but now we enter the download state before loading the
    // cgame
    CL_InitDownloads()?;

    // make sure the game starts
    Cvar_Set(c!("cl_paused"), c!("0"))?;
    Ok(())
}

//=====================================================================

/*
=====================
CL_ParseDownload

A download message has been received from the server
=====================
*/
pub unsafe fn CL_ParseDownload(msg: &mut msg_t) -> ComResult<()> {
    let size: c_int;
    let mut data = [0u8; MAX_MSGLEN as usize];
    let block: c_int;

    // read the data
    block = MSG_ReadShort(msg)?;

    if block == 0 {
        // block zero is special, contains file size
        client!().clc.downloadSize = MSG_ReadLong(msg)?;

        Cvar_SetValue(c!("cl_downloadSize"), client!().clc.downloadSize as f32)?;

        if client!().clc.downloadSize < 0 {
            let reason = MSG_ReadString(msg)?;
            return com_err!(ERR_DROP as c_int, c!("%s"), reason);
        }
    }

    size = MSG_ReadShort(msg)?;
    if size > 0 {
        if size <= MAX_MSGLEN {
            MSG_ReadData(msg, &mut data[..size as usize])?;
        } else {
            // the C writes past data here (see the module notes)
            MSG_ReadData(msg, &mut data[..MAX_MSGLEN as usize])?;
            for _ in MAX_MSGLEN..size {
                MSG_ReadByte(msg)?;
            }
        }
    }

    if client!().clc.downloadBlock != block {
        com_dprintf!(c!("CL_ParseDownload: Expected block %d, got %d\n"), client!().clc.downloadBlock, block);
        return Ok(());
    }

    // open the file if not opened yet
    if client!().clc.download == 0 {
        if client!().clc.downloadTempName[0] == 0 {
            com_printf!(c!("Server sending download, but no download was requested\n"));
            CL_AddReliableCommand(c!("stopdl"))?;
            return Ok(());
        }

        client!().clc.download = FS_SV_FOpenFileWrite(client!().clc.downloadTempName.as_ptr())?;

        if client!().clc.download == 0 {
            com_printf!(c!("Could not create %s\n"), client!().clc.downloadTempName.as_ptr());
            CL_AddReliableCommand(c!("stopdl"))?;
            CL_NextDownload()?;
            return Ok(());
        }
    }

    if size != 0 {
        FS_Write(data.as_ptr() as *const c_void, size.min(MAX_MSGLEN), client!().clc.download)?;
    }

    CL_AddReliableCommand(va!(c!("nextdl %d"), client!().clc.downloadBlock))?;
    client!().clc.downloadBlock += 1;

    client!().clc.downloadCount = client!().clc.downloadCount.wrapping_add(size);

    // So UI gets access to it
    Cvar_SetValue(c!("cl_downloadCount"), client!().clc.downloadCount as f32)?;

    if size == 0 {
        // A zero length block means EOF
        if client!().clc.download != 0 {
            FS_FCloseFile(client!().clc.download)?;
            client!().clc.download = 0;

            // rename the file
            FS_SV_Rename(client!().clc.downloadTempName.as_ptr(), client!().clc.downloadName.as_ptr())?;
        }
        client!().clc.downloadName[0] = 0;
        client!().clc.downloadTempName[0] = 0;
        Cvar_Set(c!("cl_downloadName"), c!(""))?;

        // send intentions now
        // We need this because without it, we would hold the last nextdl and then start
        // loading right away.  If we take a while to load, the server is happily trying
        // to send us that last block over and over.
        // Write it twice to help make sure we acknowledge the download
        CL_WritePacket()?;
        CL_WritePacket()?;

        // get another file if needed
        CL_NextDownload()?;
    }
    Ok(())
}

/*
=====================
CL_ParseCommandString

Command strings are just saved off until cgame asks for them
when it transitions a snapshot
=====================
*/
pub unsafe fn CL_ParseCommandString(msg: &mut msg_t) -> ComResult<()> {
    parse_command_string(CLIENT.get(), msg)
}

pub unsafe fn parse_command_string(ctx: &mut Client, msg: &mut msg_t) -> ComResult<()> {
    let s: *mut c_char;
    let seq: c_int;
    let index: c_int;

    seq = MSG_ReadLong(msg)?;
    s = MSG_ReadString(msg)?;

    // see if we have already executed stored it off
    if ctx.clc.serverCommandSequence >= seq {
        return Ok(());
    }
    ctx.clc.serverCommandSequence = seq;

    index = seq & (MAX_RELIABLE_COMMANDS - 1);
    Q_strncpyz(
        ctx.clc.serverCommands[index as usize].as_mut_ptr(),
        s,
        std::mem::size_of_val(&ctx.clc.serverCommands[index as usize]) as c_int,
    );
    Ok(())
}

/*
=====================
CL_ParseServerMessage
=====================
*/
pub unsafe fn CL_ParseServerMessage(msg: &mut msg_t) -> ComResult<()> {
    let mut cmd: c_int;

    if cl_shownet.get().integer() == 1 {
        com_printf!(c!("%i "), (*msg).cursize);
    } else if cl_shownet.get().integer() >= 2 {
        com_printf!(c!("------------------\n"));
    }

    MSG_Bitstream(msg);

    // get the reliable sequence acknowledge number
    client!().clc.reliableAcknowledge = MSG_ReadLong(msg)?;
    //
    if client!().clc.reliableAcknowledge < client!().clc.reliableSequence.wrapping_sub(MAX_RELIABLE_COMMANDS) {
        client!().clc.reliableAcknowledge = client!().clc.reliableSequence;
    }

    //
    // parse the message
    //
    loop {
        if (*msg).readcount > (*msg).cursize {
            return com_err!(ERR_DROP as c_int, c!("CL_ParseServerMessage: read past end of server message"));
        }

        cmd = MSG_ReadByte(msg)?;

        if cmd == svc_EOF as c_int {
            SHOWNET(msg, crate::cs!("END OF MESSAGE"));
            break;
        }

        if cl_shownet.get().integer() >= 2 {
            // svc_strings[-1] in the C when the message ran out (see the module notes)
            if !(0..256).contains(&cmd) || svc_strings[cmd as usize].is_none() {
                com_printf!(c!("%3i:BAD CMD %i\n"), (*msg).readcount - 1, cmd);
            } else {
                SHOWNET(msg, svc_strings[cmd as usize].unwrap().as_ptr() as *mut c_char);
            }
        }

        // other commands
        match cmd as u32 {
            svc_nop => {}
            svc_serverCommand => CL_ParseCommandString(msg)?,
            svc_gamestate => CL_ParseGamestate(msg)?,
            svc_snapshot => CL_ParseSnapshot(msg)?,
            svc_download => CL_ParseDownload(msg)?,
            _ => return com_err!(ERR_DROP as c_int, c!("CL_ParseServerMessage: Illegible server message\n")),
        }
    }
    Ok(())
}
