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

use crate::types::{ClGuard, ClState};
use q3shared::com_err;
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, CStr, CString};

use crate::cl_console::Con_Close;
use crate::cl_input::CL_WritePacket;
use crate::cl_main::{cl_shownet, CL_AddReliableCommand, CL_ClearState, CL_InitDownloads, CL_NextDownload};
use crate::shared::*;

/// The C string in a `c_char` buffer, up to its first NUL (the whole
/// buffer, when it has none)
pub fn cstring_of(buf: &[c_char]) -> CString {
    CString::new(buf.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect::<Vec<u8>>()).unwrap_or_default()
}

/// Configstring `i` of a gamestate (the empty string for an offset that is
/// not inside the string data)
pub fn config_string(gs: &gameState_t, i: usize) -> CString {
    let off = gs.stringOffsets.get(i).copied().unwrap_or(0).max(0) as usize;
    cstring_of(gs.stringData.get(off..).unwrap_or(&[]))
}

/// `strcpy` of `s` into a buffer of the C's size, cut (and terminated) to fit
pub fn copy_cstr(dest: &mut [c_char], s: &CStr) {
    Q_strncpyz(dest, s)
}

const fn svc_names() -> [Option<&'static CStr>; 256] {
    let mut a: [Option<&'static CStr>; 256] = [None; 256];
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

pub static svc_strings: [Option<&CStr>; 256] = svc_names();

pub fn SHOWNET(msg: &msg_t, s: &CStr) {
    if cl_shownet.get().integer() >= 2 {
        com_printf!(c!("%3i:%s\n"), msg.readcount - 1, s.as_ptr());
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
pub fn CL_DeltaEntity(
    cl: &mut ClState,
    msg: &mut msg_t,
    frame: &mut clSnapshot_t,
    newnum: c_int,
    old: &entityState_t,
    unchanged: bool,
) -> ComResult<()> {
    // save the parsed entity state into the big circular buffer so
    // it can be used as the source for a later delta
    let slot = (cl.cl.parseEntitiesNum & (MAX_PARSE_ENTITIES - 1)) as usize;
    let state = &mut cl.cl.parseEntities[slot];

    if unchanged {
        *state = *old;
    } else {
        MSG_ReadDeltaEntity(msg, old, state, newnum)?;
    }

    if state.number == (MAX_GENTITIES - 1) {
        return Ok(()); // entity was delta removed
    }
    cl.cl.parseEntitiesNum = cl.cl.parseEntitiesNum.wrapping_add(1);
    frame.numEntities += 1;
    Ok(())
}

/// The C's "next entity of the old frame" step, repeated four times in
/// CL_ParsePacketEntities: the entity `oldindex` of the old frame (a copy:
/// the ring slot it came from is rewritten as the new frame is parsed) and
/// its number; past the last one the number is 99999.
fn next_old(cl: &ClState, oldframe: Option<&clSnapshot_t>, oldindex: c_int, oldstate: &mut entityState_t) -> c_int {
    match oldframe {
        Some(f) if oldindex < f.numEntities => {
            *oldstate = cl.cl.parseEntities[(f.parseEntitiesNum.wrapping_add(oldindex) & (MAX_PARSE_ENTITIES - 1)) as usize];
            oldstate.number
        }
        _ => 99999,
    }
}

/*
==================
CL_ParsePacketEntities

==================
*/
pub fn CL_ParsePacketEntities(
    cl: &mut ClState,
    msg: &mut msg_t,
    oldframe: Option<&clSnapshot_t>,
    newframe: &mut clSnapshot_t,
) -> ComResult<()> {
    let mut newnum: c_int;
    let mut oldstate = entityState_t::default();
    let mut oldindex: c_int;
    let mut oldnum: c_int;

    newframe.parseEntitiesNum = cl.cl.parseEntitiesNum;
    newframe.numEntities = 0;

    // delta from the entities present in oldframe
    oldindex = 0;
    oldnum = next_old(cl, oldframe, oldindex, &mut oldstate);

    loop {
        // read the entity index number
        newnum = MSG_ReadBits(msg, GENTITYNUM_BITS)?;

        if newnum == (MAX_GENTITIES - 1) {
            break;
        }

        if msg.readcount > msg.cursize {
            return com_err!(ERR_DROP as c_int, c!("CL_ParsePacketEntities: end of message"));
        }

        while oldnum < newnum {
            // one or more entities from the old packet are unchanged
            if cl_shownet.get().integer() == 3 {
                com_printf!(c!("%3i:  unchanged: %i\n"), msg.readcount, oldnum);
            }
            CL_DeltaEntity(cl, msg, newframe, oldnum, &oldstate, true)?;

            oldindex += 1;

            oldnum = next_old(cl, oldframe, oldindex, &mut oldstate);
        }
        if oldnum == newnum {
            // delta from previous state
            if cl_shownet.get().integer() == 3 {
                com_printf!(c!("%3i:  delta: %i\n"), msg.readcount, newnum);
            }
            CL_DeltaEntity(cl, msg, newframe, newnum, &oldstate, false)?;

            oldindex += 1;

            oldnum = next_old(cl, oldframe, oldindex, &mut oldstate);
            continue;
        }

        if oldnum > newnum {
            // delta from baseline
            if cl_shownet.get().integer() == 3 {
                com_printf!(c!("%3i:  baseline: %i\n"), msg.readcount, newnum);
            }
            let baseline = cl.cl.entityBaselines[newnum as usize];
            CL_DeltaEntity(cl, msg, newframe, newnum, &baseline, false)?;
            continue;
        }
    }

    // any remaining entities in the old frame are copied over
    while oldnum != 99999 {
        // one or more entities from the old packet are unchanged
        if cl_shownet.get().integer() == 3 {
            com_printf!(c!("%3i:  unchanged: %i\n"), msg.readcount, oldnum);
        }
        CL_DeltaEntity(cl, msg, newframe, oldnum, &oldstate, true)?;

        oldindex += 1;

        oldnum = next_old(cl, oldframe, oldindex, &mut oldstate);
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
pub fn CL_ParseSnapshot(cl: &mut ClState, msg: &mut msg_t) -> ComResult<()> {
    let len: c_int;
    let mut old: Option<clSnapshot_t> = None;
    let mut newSnap = clSnapshot_t::default();
    let deltaNum: c_int;
    let mut oldMessageNum: c_int;
    let mut packetNum: c_int;

    // get the reliable sequence acknowledge number
    // NOTE: now sent with all server to client messages
    //clc.reliableAcknowledge = MSG_ReadLong( msg )?;

    // read in the new snapshot to a temporary buffer
    // we will only copy to cl.snap if it is valid

    // we will have read any new server commands in this
    // message before we got to svc_snapshot
    newSnap.serverCommandNum = cl.clc.serverCommandSequence;

    newSnap.serverTime = MSG_ReadLong(msg)?;

    newSnap.messageNum = cl.clc.serverMessageSequence;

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
        cl.clc.demowaiting = 0; // we can start recording now
    } else {
        // a copy: the player state and the entity ring position are all
        // the parse reads of it
        let o = cl.cl.snapshots[(newSnap.deltaNum & PACKET_MASK) as usize];
        if o.valid == 0 {
            // should never happen
            com_printf!(c!("Delta from invalid frame (not supposed to happen!).\n"));
        } else if o.messageNum != newSnap.deltaNum {
            // The frame that the server did the delta from
            // is too old, so we can't reconstruct it properly.
            com_printf!(c!("Delta frame too old.\n"));
        } else if cl.cl.parseEntitiesNum.wrapping_sub(o.parseEntitiesNum) > MAX_PARSE_ENTITIES - 128 {
            com_printf!(c!("Delta parseEntitiesNum too old.\n"));
        } else {
            newSnap.valid = 1; // valid delta parse
        }
        old = Some(o);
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
    SHOWNET(msg, c"playerstate");
    MSG_ReadDeltaPlayerstate(msg, old.as_ref().map(|o| &o.ps), &mut newSnap.ps)?;

    // read packet entities
    SHOWNET(msg, c"packet entities");
    CL_ParsePacketEntities(cl, msg, old.as_ref(), &mut newSnap)?;

    // if not valid, dump the entire thing now that it has
    // been properly read
    if newSnap.valid == 0 {
        return Ok(());
    }

    // clear the valid flags of any snapshots between the last
    // received and this one, so if there was a dropped packet
    // it won't look like something valid to delta from next
    // time we wrap around in the buffer
    oldMessageNum = cl.cl.snap.messageNum.wrapping_add(1);

    if newSnap.messageNum.wrapping_sub(oldMessageNum) >= PACKET_BACKUP {
        oldMessageNum = newSnap.messageNum.wrapping_sub(PACKET_BACKUP - 1);
    }
    while oldMessageNum < newSnap.messageNum {
        cl.cl.snapshots[(oldMessageNum & PACKET_MASK) as usize].valid = 0;
        oldMessageNum += 1;
    }

    // copy to the current good spot
    cl.cl.snap = newSnap;
    cl.cl.snap.ping = 999;
    // calculate ping time
    for i in 0..PACKET_BACKUP {
        packetNum = cl.clc.netchan.outgoingSequence.wrapping_sub(1).wrapping_sub(i) & PACKET_MASK;
        if cl.cl.snap.ps.commandTime >= cl.cl.outPackets[packetNum as usize].p_serverTime {
            cl.cl.snap.ping = cl.cls.realtime.wrapping_sub(cl.cl.outPackets[packetNum as usize].p_realtime);
            break;
        }
    }
    // save the frame off in the backup array for later delta comparisons
    cl.cl.snapshots[(cl.cl.snap.messageNum & PACKET_MASK) as usize] = cl.cl.snap;

    if cl_shownet.get().integer() == 3 {
        com_printf!(
            c!("   snapshot:%i  delta:%i  ping:%i\n"),
            cl.cl.snap.messageNum,
            cl.cl.snap.deltaNum,
            cl.cl.snap.ping
        );
    }

    cl.cl.newSnapshots = 1;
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
pub fn CL_SystemInfoChanged(cl: &mut ClState) -> ComResult<()> {
    let systemInfo = config_string(&cl.cl.gameState, CS_SYSTEMINFO as usize);
    // NOTE TTimo:
    // when the serverId changes, any further messages we send to the server will use this new serverId
    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=475
    // in some cases, outdated cp commands might get sent with this news serverId
    cl.cl.serverId = c_atoi(&Info_ValueForKey(&systemInfo, c"sv_serverid"));

    // don't set any vars when playing a demo
    if cl.clc.demoplaying != 0 {
        return Ok(());
    }

    let s = Info_ValueForKey(&systemInfo, c"sv_cheats");
    if c_atoi(&s) == 0 {
        Cvar_SetCheatState()?;
    }

    // check pure server string
    let s = Info_ValueForKey(&systemInfo, c"sv_paks");
    let t = Info_ValueForKey(&systemInfo, c"sv_pakNames");
    FS_PureServerSetLoadedPaks(&s, &t)?;

    let s = Info_ValueForKey(&systemInfo, c"sv_referencedPaks");
    let t = Info_ValueForKey(&systemInfo, c"sv_referencedPakNames");
    FS_PureServerSetReferencedPaks(&s, &t);

    let mut gameSet = false;
    // scan through all the variables in the systeminfo and locally set cvars to match
    let mut s: &CStr = &systemInfo;
    loop {
        let (key, value) = Info_NextPair(&mut s);
        if key.as_bytes().is_empty() {
            break;
        }
        // ehw!
        if Q_stricmp(&key, c"fs_game") == 0 {
            gameSet = true;
        }

        Cvar_Set(&key, &value)?;
    }
    // if game folder should not be set and it is set at the client side
    if !gameSet && !Cvar_VariableString(c"fs_game").as_bytes().is_empty() {
        Cvar_Set(c"fs_game", c"")?;
    }
    cl.cl_connectedToPureServer = c_ftoi(Cvar_VariableValue(c"sv_pure"));
    Ok(())
}

/*
==================
CL_ParseGamestate
==================
*/
pub fn CL_ParseGamestate(g: &mut ClGuard, msg: &mut msg_t) -> ComResult<()> {
    let mut i: c_int;
    let mut newnum: c_int;
    let nullstate = entityState_t::default();
    let mut cmd: c_int;

    Con_Close(g);

    g.clc.connectPacketCount = 0;

    // wipe local client state
    CL_ClearState(g);

    // a gamestate always marks a server command sequence
    g.clc.serverCommandSequence = MSG_ReadLong(msg)?;

    // parse all the configstrings and baselines
    g.cl.gameState.dataCount = 1; // leave a 0 at the beginning for uninitialized configstrings
    loop {
        cmd = MSG_ReadByte(msg)?;

        if cmd == svc_EOF as c_int {
            break;
        }

        if cmd == svc_configstring as c_int {
            i = MSG_ReadShort(msg)?;
            if i < 0 || i >= MAX_CONFIGSTRINGS {
                return com_err!(ERR_DROP as c_int, c!("configstring > MAX_CONFIGSTRINGS"));
            }
            let s = MSG_ReadBigString(msg)?;
            let bytes = s.as_bytes_with_nul();
            let len = bytes.len() as c_int - 1;

            if len + 1 + g.cl.gameState.dataCount > MAX_GAMESTATE_CHARS {
                return com_err!(ERR_DROP as c_int, c!("MAX_GAMESTATE_CHARS exceeded"));
            }

            // append it to the gameState string buffer
            let gs = &mut g.cl.gameState;
            gs.stringOffsets[i as usize] = gs.dataCount;
            let at = gs.dataCount as usize;
            for (d, &b) in gs.stringData[at..at + bytes.len()].iter_mut().zip(bytes) {
                *d = b as c_char;
            }
            gs.dataCount += len + 1;
        } else if cmd == svc_baseline as c_int {
            newnum = MSG_ReadBits(msg, GENTITYNUM_BITS)?;
            if newnum < 0 || newnum >= MAX_GENTITIES {
                return com_err!(ERR_DROP as c_int, c!("Baseline number out of range: %i"), newnum);
            }
            MSG_ReadDeltaEntity(msg, &nullstate, &mut g.cl.entityBaselines[newnum as usize], newnum)?;
        } else {
            return com_err!(ERR_DROP as c_int, c!("CL_ParseGamestate: bad command byte"));
        }
    }

    g.clc.clientNum = MSG_ReadLong(msg)?;
    // read the checksum feed
    g.clc.checksumFeed = MSG_ReadLong(msg)?;

    // parse serverId and other cvars
    CL_SystemInfoChanged(g)?;

    // reinitialize the filesystem if the game directory has changed
    let feed = g.clc.checksumFeed;
    g.released(|| FS_ConditionalRestart(feed))?;

    // This used to call CL_StartHunkUsers, but now we enter the download state before loading the
    // cgame
    CL_InitDownloads(g)?;

    // make sure the game starts
    Cvar_Set(c"cl_paused", c"0")?;
    Ok(())
}

//=====================================================================

/*
=====================
CL_ParseDownload

A download message has been received from the server
=====================
*/
pub fn CL_ParseDownload(g: &mut ClGuard, msg: &mut msg_t) -> ComResult<()> {
    let size: c_int;
    let mut data = [0u8; MAX_MSGLEN as usize];
    let block: c_int;

    // read the data
    block = MSG_ReadShort(msg)?;

    if block == 0 {
        // block zero is special, contains file size
        g.clc.downloadSize = MSG_ReadLong(msg)?;

        Cvar_SetValue(c"cl_downloadSize", g.clc.downloadSize as f32)?;

        if g.clc.downloadSize < 0 {
            let reason = MSG_ReadString(msg)?;
            return com_err!(ERR_DROP as c_int, c!("%s"), reason.as_ptr());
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

    if g.clc.downloadBlock != block {
        com_dprintf!(c!("CL_ParseDownload: Expected block %d, got %d\n"), g.clc.downloadBlock, block);
        return Ok(());
    }

    // open the file if not opened yet
    if g.clc.download == 0 {
        if g.clc.downloadTempName[0] == 0 {
            com_printf!(c!("Server sending download, but no download was requested\n"));
            CL_AddReliableCommand(g, c"stopdl")?;
            return Ok(());
        }

        let temp = cstring_of(&g.clc.downloadTempName);
        g.clc.download = FS_SV_FOpenFileWrite(&temp)?;

        if g.clc.download == 0 {
            com_printf!(c!("Could not create %s\n"), temp.as_ptr());
            CL_AddReliableCommand(g, c"stopdl")?;
            CL_NextDownload(g)?;
            return Ok(());
        }
    }

    if size != 0 {
        FS_Write(&data[..size.min(MAX_MSGLEN) as usize], g.clc.download)?;
    }

    let nextdl = va!(c"nextdl %d", g.clc.downloadBlock);
    CL_AddReliableCommand(g, &nextdl)?;
    g.clc.downloadBlock += 1;

    g.clc.downloadCount = g.clc.downloadCount.wrapping_add(size);

    // So UI gets access to it
    Cvar_SetValue(c"cl_downloadCount", g.clc.downloadCount as f32)?;

    if size == 0 {
        // A zero length block means EOF
        if g.clc.download != 0 {
            FS_FCloseFile(g.clc.download)?;
            g.clc.download = 0;

            // rename the file
            FS_SV_Rename(&cstring_of(&g.clc.downloadTempName), &cstring_of(&g.clc.downloadName))?;
        }
        g.clc.downloadName[0] = 0;
        g.clc.downloadTempName[0] = 0;
        Cvar_Set(c"cl_downloadName", c"")?;

        // send intentions now
        // We need this because without it, we would hold the last nextdl and then start
        // loading right away.  If we take a while to load, the server is happily trying
        // to send us that last block over and over.
        // Write it twice to help make sure we acknowledge the download
        CL_WritePacket(g)?;
        CL_WritePacket(g)?;

        // get another file if needed
        CL_NextDownload(g)?;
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
pub fn CL_ParseCommandString(cl: &mut ClState, msg: &mut msg_t) -> ComResult<()> {
    let seq = MSG_ReadLong(msg)?;
    let s = MSG_ReadString(msg)?;

    // see if we have already executed stored it off
    if cl.clc.serverCommandSequence >= seq {
        return Ok(());
    }
    cl.clc.serverCommandSequence = seq;

    let index = seq & (MAX_RELIABLE_COMMANDS - 1);
    copy_cstr(&mut cl.clc.serverCommands[index as usize], &s);
    Ok(())
}

/*
=====================
CL_ParseServerMessage
=====================
*/
pub fn CL_ParseServerMessage(g: &mut ClGuard, msg: &mut msg_t) -> ComResult<()> {
    let mut cmd: c_int;

    if cl_shownet.get().integer() == 1 {
        com_printf!(c!("%i "), msg.cursize);
    } else if cl_shownet.get().integer() >= 2 {
        com_printf!(c!("------------------\n"));
    }

    MSG_Bitstream(msg);

    // get the reliable sequence acknowledge number
    g.clc.reliableAcknowledge = MSG_ReadLong(msg)?;
    //
    if g.clc.reliableAcknowledge < g.clc.reliableSequence.wrapping_sub(MAX_RELIABLE_COMMANDS) {
        g.clc.reliableAcknowledge = g.clc.reliableSequence;
    }

    //
    // parse the message
    //
    loop {
        if msg.readcount > msg.cursize {
            return com_err!(ERR_DROP as c_int, c!("CL_ParseServerMessage: read past end of server message"));
        }

        cmd = MSG_ReadByte(msg)?;

        if cmd == svc_EOF as c_int {
            SHOWNET(msg, c"END OF MESSAGE");
            break;
        }

        if cl_shownet.get().integer() >= 2 {
            // svc_strings[-1] in the C when the message ran out (see the module notes)
            match usize::try_from(cmd).ok().and_then(|c| svc_strings.get(c).copied().flatten()) {
                Some(name) => SHOWNET(msg, name),
                None => com_printf!(c!("%3i:BAD CMD %i\n"), msg.readcount - 1, cmd),
            }
        }

        // other commands
        match cmd as u32 {
            svc_nop => {}
            svc_serverCommand => CL_ParseCommandString(g, msg)?,
            svc_gamestate => CL_ParseGamestate(g, msg)?,
            svc_snapshot => CL_ParseSnapshot(g, msg)?,
            svc_download => CL_ParseDownload(g, msg)?,
            _ => return com_err!(ERR_DROP as c_int, c!("CL_ParseServerMessage: Illegible server message\n")),
        }
    }
    Ok(())
}
