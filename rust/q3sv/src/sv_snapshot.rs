//! sv_snapshot.c: building each client's snapshot (which entities it can
//! see, through portals too), delta-encoding it onto the message, rate
//! control, and sending the messages each frame.
//!
//! A normal server packet will look like:
//!
//! ```text
//! 4	sequence number (high bit set if an oversize fragment)
//! <optional reliable commands>
//! 1	svc_snapshot
//! 4	last client reliable command
//! 4	serverTime
//! 1	lastframe for delta compression
//! 1	snapFlags
//! 1	areaBytes
//! <areabytes>
//! <playerstate>
//! <packetentities>
//! ```
//!
//! Undefined in the C, stopped at the bound here:
//! - SVF_CLIENTMASK with a negative `ps.clientNum` shifts `1` by a
//!   negative count; the entity is not sent here.
//! - `SV_RateMsec` divides by the rate, which is 0 for a client whose
//!   userinfo was never parsed and sv_maxRate 0; a rate of 0 counts as 1
//!   here.
//! - The C sorts the entity numbers with `qsort` and a comparator that
//!   calls Com_Error on two equal numbers. Any comparison sort compares
//!   two equal elements that end up adjacent, so the C always reaches that
//!   error for a duplicate (with two or more numbers); here the numbers
//!   are sorted, then checked for an adjacent pair: the same Com_Error,
//!   with no comparator longjmp'ing out of libc.
//!
//! Kept from the C: when an entity's clusters overflowed `clusternums`,
//! the `lastCluster` scan treats a hit at exactly `lastCluster` as not
//! visible and running off the end as visible (`if (l ==
//! svEnt->lastCluster) continue;`).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::com_err;
use q3shared::error::ComResult;
use std::ffi::{c_int, CStr};

use q3shared::c;
use qcommon::cm::load::{CM_LeafArea, CM_LeafCluster};
use qcommon::cm::test::{CM_AreasConnected, CM_ClusterPVS, CM_PointLeafnum, CM_WriteAreaBits};
use qcommon::cvar::Cvar_Set;
use qcommon::msg::{
    MSG_Clear, MSG_Init, MSG_WriteBits, MSG_WriteByte, MSG_WriteData, MSG_WriteDeltaEntity, MSG_WriteDeltaPlayerstate,
    MSG_WriteLong, MSG_WriteString,
};
use qcommon::net_chan::NA_LOOPBACK;

use crate::engine::Sys_IsLANAddress;
use crate::state::{Client, Server, ServerState, ServerStatic, SvEntity, SvState};
use crate::sv_client::SV_WriteDownloadToClient;
use crate::sv_game::{sv_entity_num, SV_GameClientNum, SV_GentityNum};
use crate::sv_main::*;
use crate::sv_net_chan::{SV_Netchan_Transmit, SV_Netchan_TransmitNextFragment};
use q3types::*;

/// Writes a delta update of an entityState_t list to the message.
pub(crate) unsafe fn SV_EmitPacketEntities(
    svs: &ServerStatic,
    sv: &Server,
    from: Option<&clientSnapshot_t>,
    to: &clientSnapshot_t,
    msg: &mut msg_t,
) -> ComResult<()> {
    let mut oldent: Option<&entityState_t> = None;
    let mut newent: Option<&entityState_t> = None;
    let mut oldnum: c_int;
    let mut newnum: c_int;

    // generate the delta update
    let from_num_entities = from.map_or(0, |f| f.num_entities);

    let mut newindex: c_int = 0;
    let mut oldindex: c_int = 0;
    while newindex < to.num_entities || oldindex < from_num_entities {
        if newindex >= to.num_entities {
            newnum = 9999;
        } else {
            let e = svs.snapshot_entity(to.first_entity.wrapping_add(newindex));
            newent = Some(e);
            newnum = e.number;
        }

        if oldindex >= from_num_entities {
            oldnum = 9999;
        } else {
            let e = svs.snapshot_entity(from.unwrap().first_entity.wrapping_add(oldindex));
            oldent = Some(e);
            oldnum = e.number;
        }

        if newnum == oldnum {
            // delta update from old position
            // because the force parm is qfalse, this will not result
            // in any bytes being emited if the entity has not changed at all
            MSG_WriteDeltaEntity(msg, oldent, newent, false)?;
            oldindex += 1;
            newindex += 1;
            continue;
        }

        if newnum < oldnum {
            // this is a new entity, send it from the baseline
            MSG_WriteDeltaEntity(msg, Some(&sv.svEntities[newnum as usize].baseline), newent, true)?;
            newindex += 1;
            continue;
        }

        if newnum > oldnum {
            // the old entity isn't present in the new message
            MSG_WriteDeltaEntity(msg, oldent, None, true)?;
            oldindex += 1;
            continue;
        }
    }

    MSG_WriteBits(msg, MAX_GENTITIES - 1, GENTITYNUM_BITS)?; // end of packetentities
    Ok(())
}

pub(crate) unsafe fn SV_WriteSnapshotToClient(st: &ServerState, cl: usize, msg: &mut msg_t) -> ComResult<()> {
    let svs = &st.svs;
    let client = &svs.clients[cl];
    let oldframe: Option<&clientSnapshot_t>;
    let lastframe: c_int;

    // this is the snapshot we are creating
    let frame = &client.frames[(client.netchan.outgoingSequence & PACKET_MASK) as usize];

    // try to use a previous frame as the source for delta compressing the snapshot
    if client.deltaMessage <= 0 || client.state != CS_ACTIVE {
        // client is asking for a retransmit
        oldframe = None;
        lastframe = 0;
    } else if client.netchan.outgoingSequence.wrapping_sub(client.deltaMessage) >= PACKET_BACKUP - 3 {
        // client hasn't gotten a good message through in a long time
        com_dprintf!(c!("%s: Delta request from out of date packet.\n"), client.name.as_ptr());
        oldframe = None;
        lastframe = 0;
    } else {
        // we have a valid snapshot to delta from
        let of = &client.frames[(client.deltaMessage & PACKET_MASK) as usize];
        // the snapshot's entities may still have rolled off the buffer, though
        if of.first_entity <= svs.nextSnapshotEntities.wrapping_sub(svs.numSnapshotEntities()) {
            com_dprintf!(c!("%s: Delta request from out of date entities.\n"), client.name.as_ptr());
            oldframe = None;
            lastframe = 0;
        } else {
            oldframe = Some(of);
            lastframe = client.netchan.outgoingSequence.wrapping_sub(client.deltaMessage);
        }
    }

    MSG_WriteByte(msg, svc_snapshot as c_int)?;

    // NOTE, MRE: now sent at the start of every message from server to client
    // let the client know which reliable clientCommands we have received
    //MSG_WriteLong( msg, client->lastClientCommand );

    // send over the current server time so the client can drift
    // its view of time to try to match
    MSG_WriteLong(msg, svs.time)?;

    // what we are delta'ing from
    MSG_WriteByte(msg, lastframe)?;

    let mut snapFlags = svs.snapFlagServerBit;
    if client.rateDelayed != 0 {
        snapFlags |= SNAPFLAG_RATE_DELAYED;
    }
    if client.state != CS_ACTIVE {
        snapFlags |= SNAPFLAG_NOT_ACTIVE;
    }

    MSG_WriteByte(msg, snapFlags)?;

    // send over the areabits
    MSG_WriteByte(msg, frame.areabytes)?;
    MSG_WriteData(msg, &frame.areabits[..frame.areabytes as usize])?;

    // delta encode the playerstate
    MSG_WriteDeltaPlayerstate(msg, oldframe.map(|o| &o.ps), &frame.ps)?;

    // delta encode the entities
    SV_EmitPacketEntities(svs, &st.sv, oldframe, frame, msg)?;

    // padding for rate debugging
    if sv_padPackets.get().integer() != 0 {
        for _i in 0..sv_padPackets.get().integer() {
            MSG_WriteByte(msg, svc_nop as c_int)?;
        }
    }
    Ok(())
}

/// (re)send all server commands the client hasn't acknowledged yet
pub(crate) unsafe fn SV_UpdateServerCommandsToClient(client: &mut client_t, msg: &mut msg_t) -> ComResult<()> {
    // write any unacknowledged serverCommands
    let mut i = client.reliableAcknowledge.wrapping_add(1);
    while i <= client.reliableSequence {
        MSG_WriteByte(msg, svc_serverCommand as c_int)?;
        MSG_WriteLong(msg, i)?;
        MSG_WriteString(
            msg,
            CStr::from_ptr(client.reliableCommands[(i & (MAX_RELIABLE_COMMANDS - 1)) as usize].as_ptr()),
        )?;
        i = i.wrapping_add(1);
    }
    client.reliableSent = client.reliableSequence;
    Ok(())
}

/*
=============================================================================

Build a client snapshot structure

=============================================================================
*/

pub(crate) const MAX_SNAPSHOT_ENTITIES: usize = 1024;

pub struct snapshotEntityNumbers_t {
    pub numSnapshotEntities: c_int,
    pub snapshotEntities: [c_int; MAX_SNAPSHOT_ENTITIES],
}

pub(crate) unsafe fn SV_AddEntToSnapshot(
    snapshotCounter: c_int,
    svEnt: &mut SvEntity,
    gEnt: *mut sharedEntity_t,
    eNums: &mut snapshotEntityNumbers_t,
) {
    // if we have already added this entity to this snapshot, don't add again
    if svEnt.snapshotCounter == snapshotCounter {
        return;
    }
    svEnt.snapshotCounter = snapshotCounter;

    // if we are full, silently discard entities
    if eNums.numSnapshotEntities == MAX_SNAPSHOT_ENTITIES as c_int {
        return;
    }

    eNums.snapshotEntities[eNums.numSnapshotEntities as usize] = (*gEnt).s.number;
    eNums.numSnapshotEntities += 1;
}

pub(crate) unsafe fn SV_AddEntitiesVisibleFromPoint(
    sv: &mut Server,
    origin: *const f32,
    frame: &mut clientSnapshot_t,
    eNums: &mut snapshotEntityNumbers_t,
    _portal: c_int,
) -> ComResult<()> {
    // during an error shutdown message we may need to transmit
    // the shutdown message after the server has shutdown, so
    // specfically check for it
    if sv.state == SvState::Dead {
        return Ok(());
    }

    let leafnum = CM_PointLeafnum(origin);
    let clientarea = CM_LeafArea(leafnum)?;
    let clientcluster = CM_LeafCluster(leafnum)?;

    // calculate the visible areas
    frame.areabytes = CM_WriteAreaBits(frame.areabits.as_mut_ptr(), clientarea);

    let clientpvs = CM_ClusterPVS(clientcluster);

    let mut e: c_int = 0;
    while e < sv.num_entities {
        let ent = SV_GentityNum(sv, e);
        e += 1;
        let e = e - 1;

        // never send entities that aren't linked in
        if (*ent).r.linked == 0 {
            continue;
        }

        if (*ent).s.number != e {
            com_dprintf!(c!("FIXING ENT->S.NUMBER!!!\n"));
            (*ent).s.number = e;
        }

        // entities can be flagged to explicitly not be sent to the client
        if (*ent).r.svFlags & SVF_NOCLIENT != 0 {
            continue;
        }

        // entities can be flagged to be sent to only one client
        if (*ent).r.svFlags & SVF_SINGLECLIENT != 0 && (*ent).r.singleClient != frame.ps.clientNum {
            continue;
        }
        // entities can be flagged to be sent to everyone but one client
        if (*ent).r.svFlags & SVF_NOTSINGLECLIENT != 0 && (*ent).r.singleClient == frame.ps.clientNum {
            continue;
        }
        // entities can be flagged to be sent to a given mask of clients
        if (*ent).r.svFlags & SVF_CLIENTMASK != 0 {
            if frame.ps.clientNum >= 32 {
                return com_err!(ERR_DROP as c_int, c!("SVF_CLIENTMASK: cientNum > 32\n"));
            }
            if frame.ps.clientNum < 0 {
                continue; // 1 << negative: see the module doc
            }
            if !(*ent).r.singleClient & (1 << frame.ps.clientNum) != 0 {
                continue;
            }
        }

        let snapshotCounter = sv.snapshotCounter;
        let svEnt = &mut sv.svEntities[sv_entity_num(ent)?];

        // don't double add an entity through portals
        if svEnt.snapshotCounter == snapshotCounter {
            continue;
        }

        // broadcast entities are always sent
        if (*ent).r.svFlags & SVF_BROADCAST != 0 {
            SV_AddEntToSnapshot(snapshotCounter, svEnt, ent, eNums);
            continue;
        }

        // ignore if not touching a PV leaf
        // check area
        if CM_AreasConnected(clientarea, svEnt.areanum)? == 0 {
            // doors can legally straddle two areas, so
            // we may need to check another one
            if CM_AreasConnected(clientarea, svEnt.areanum2)? == 0 {
                continue; // blocked by a door
            }
        }

        let bitvector = clientpvs;
        let bit = |l: c_int| (*bitvector.offset((l >> 3) as isize) as c_int) & (1 << (l & 7)) != 0;

        // check individual leafs
        if svEnt.numClusters == 0 {
            continue;
        }
        let mut l: c_int = 0;
        let mut i: c_int = 0;
        while i < svEnt.numClusters {
            l = svEnt.clusternums[i as usize];
            if bit(l) {
                break;
            }
            i += 1;
        }

        // if we haven't found it to be visible,
        // check overflow clusters that coudln't be stored
        if i == svEnt.numClusters {
            if svEnt.lastCluster != 0 {
                while l <= svEnt.lastCluster {
                    if bit(l) {
                        break;
                    }
                    l += 1;
                }
                if l == svEnt.lastCluster {
                    continue; // not visible
                }
            } else {
                continue;
            }
        }

        // add it
        SV_AddEntToSnapshot(snapshotCounter, svEnt, ent, eNums);

        // if its a portal entity, add everything visible from its camera position
        if (*ent).r.svFlags & SVF_PORTAL != 0 {
            if (*ent).s.generic1 != 0 {
                let dir: [f32; 3] = [
                    (*ent).s.origin[0] - *origin,
                    (*ent).s.origin[1] - *origin.add(1),
                    (*ent).s.origin[2] - *origin.add(2),
                ];
                let lsq = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
                let g = (*ent).s.generic1 as f32;
                if lsq > g * g {
                    continue;
                }
            }
            SV_AddEntitiesVisibleFromPoint(sv, (*ent).s.origin2.as_ptr(), frame, eNums, 1)?;
        }
    }
    Ok(())
}

/// Decides which entities are going to be visible to the client, and
/// copies off the playerstate and areabits.
///
/// This properly handles multiple recursive portals, but the render
/// currently doesn't.
///
/// For viewing through other player's eyes, clent can be something other than client->gentity
pub(crate) unsafe fn SV_BuildClientSnapshot(st: &mut ServerState, cl: usize) -> ComResult<()> {
    let mut entityNumbers: snapshotEntityNumbers_t = std::mem::zeroed();
    let ServerState { svs, sv, .. } = st;
    let ServerStatic { clients, snapshotEntities, nextSnapshotEntities, .. } = svs;
    let client = &mut clients[cl];

    // bump the counter used to prevent double adding
    sv.snapshotCounter = sv.snapshotCounter.wrapping_add(1);

    // this is the frame we are creating
    let frame = &mut client.cl.frames[(client.cl.netchan.outgoingSequence & PACKET_MASK) as usize];

    // clear everything in this snapshot
    entityNumbers.numSnapshotEntities = 0;
    frame.areabits = [0; MAX_MAP_AREA_BYTES as usize];

    // https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=62
    frame.num_entities = 0;

    let clent = client.cl.gentity;
    if clent.is_null() || client.cl.state == CS_ZOMBIE {
        return Ok(());
    }

    // grab the current playerState_t
    let ps = SV_GameClientNum(sv, cl as c_int);
    frame.ps = *ps;

    // never send client's own entity, because it can
    // be regenerated from the playerstate
    let clientNum = frame.ps.clientNum;
    if clientNum < 0 || clientNum >= MAX_GENTITIES {
        return com_err!(ERR_DROP as c_int, c!("SV_SvEntityForGentity: bad gEnt"));
    }
    sv.svEntities[clientNum as usize].snapshotCounter = sv.snapshotCounter;

    // find the client's viewpoint
    let mut org: [f32; 3] = (*ps).origin;
    org[2] += (*ps).viewheight as f32;

    // add all the entities directly visible to the eye, which
    // may include portal entities that merge other viewpoints
    SV_AddEntitiesVisibleFromPoint(sv, org.as_ptr(), frame, &mut entityNumbers, 0)?;

    // if there were portals visible, there may be out of order entities
    // in the list which will need to be resorted for the delta compression
    // to work correctly.  This also catches the error condition
    // of an entity being included twice.
    let n = entityNumbers.numSnapshotEntities as usize;
    let nums = &mut entityNumbers.snapshotEntities[..n];
    nums.sort_unstable();
    if nums.windows(2).any(|w| w[0] == w[1]) {
        return com_err!(ERR_DROP as c_int, c!("SV_QsortEntityStates: duplicated entity"));
    }

    // now that all viewpoint's areabits have been OR'd together, invert
    // all of them to make it a mask vector, which is what the renderer wants
    for b in frame.areabits.iter_mut() {
        *b ^= 0xff;
    }

    // copy the entity states out
    let numSnapshotEntities = snapshotEntities.len() as c_int;
    frame.num_entities = 0;
    frame.first_entity = *nextSnapshotEntities;
    for &e in &entityNumbers.snapshotEntities[..n] {
        let ent = SV_GentityNum(sv, e);
        snapshotEntities[(*nextSnapshotEntities % numSnapshotEntities) as usize] = (*ent).s;
        *nextSnapshotEntities += 1;
        // this should never hit, map should always be restarted first in SV_Frame
        if *nextSnapshotEntities >= 0x7FFFFFFE {
            return com_err!(ERR_FATAL as c_int, c!("svs.nextSnapshotEntities wrapped"));
        }
        frame.num_entities += 1;
    }
    Ok(())
}

pub(crate) const HEADER_RATE_BYTES: c_int = 48; // include our header, IP header, and some overhead

/// Return the number of msec a given size message is supposed
/// to take to clear, based on the current rate
pub(crate) unsafe fn SV_RateMsec(client: &client_t, mut messageSize: c_int) -> ComResult<c_int> {
    // individual messages will never be larger than fragment size
    if messageSize > 1500 {
        messageSize = 1500;
    }
    let mut rate = client.rate;
    if sv_maxRate.get().integer() != 0 {
        if sv_maxRate.get().integer() < 1000 {
            Cvar_Set(c!("sv_MaxRate"), c!("1000"))?;
        }
        if sv_maxRate.get().integer() < rate {
            rate = sv_maxRate.get().integer();
        }
    }
    if rate == 0 {
        rate = 1; // the C divides by zero: see the module doc
    }
    Ok(messageSize.wrapping_add(HEADER_RATE_BYTES).wrapping_mul(1000).wrapping_div(rate))
}

/// Called by SV_SendClientSnapshot and SV_SendClientGameState
pub(crate) unsafe fn SV_SendMessageToClient(msg: &mut msg_t, time: c_int, client: &mut Client) -> ComResult<()> {
    // record information about the message
    let idx = (client.netchan.outgoingSequence & PACKET_MASK) as usize;
    client.frames[idx].messageSize = msg.cursize;
    client.frames[idx].messageSent = time;
    client.frames[idx].messageAcked = -1;

    // send the datagram
    SV_Netchan_Transmit(client, msg)?; //msg->cursize, msg->data );

    // set nextSnapshotTime based on rate and requested number of updates

    // local clients get snapshots every frame
    // TTimo - https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=491
    // added sv_lanForceRate check
    if client.netchan.remoteAddress.type_ == NA_LOOPBACK
        || (sv_lanForceRate.get().integer() != 0 && Sys_IsLANAddress(client.netchan.remoteAddress) != 0)
    {
        client.nextSnapshotTime = time.wrapping_sub(1);
        return Ok(());
    }

    // normal rate / snapshotMsec calculation
    let mut rateMsec = SV_RateMsec(client, msg.cursize)?;

    if rateMsec < client.snapshotMsec {
        // never send more packets than this, no matter what the rate is at
        rateMsec = client.snapshotMsec;
        client.rateDelayed = 0;
    } else {
        client.rateDelayed = 1;
    }

    client.nextSnapshotTime = time.wrapping_add(rateMsec);

    // don't pile up empty snapshots while connecting
    if client.state != CS_ACTIVE {
        // a gigantic connection message may have already put the nextSnapshotTime
        // more than a second away, so don't shorten it
        // do shorten if client is downloading
        if client.downloadName[0] == 0 && client.nextSnapshotTime < time.wrapping_add(1000) {
            client.nextSnapshotTime = time.wrapping_add(1000);
        }
    }
    Ok(())
}

/// Also called by SV_FinalMessage
pub(crate) unsafe fn SV_SendClientSnapshot(st: &mut ServerState, cl: usize) -> ComResult<()> {
    let mut msg_buf = [0u8; MAX_MSGLEN as usize];
    let mut msg: msg_t = std::mem::zeroed();

    // build the snapshot
    SV_BuildClientSnapshot(st, cl)?;

    // bots need to have their snapshots build, but
    // the query them directly without needing to be sent
    let gentity = st.svs.clients[cl].gentity;
    if !gentity.is_null() && (*gentity).r.svFlags & SVF_BOT != 0 {
        return Ok(());
    }

    MSG_Init(&mut msg, msg_buf.as_mut_ptr(), MAX_MSGLEN);
    msg.allowoverflow = 1;

    // NOTE, MRE: all server->client messages now acknowledge
    // let the client know which reliable clientCommands we have received
    MSG_WriteLong(&mut msg, st.svs.clients[cl].lastClientCommand)?;

    // (re)send any reliable server commands
    SV_UpdateServerCommandsToClient(&mut st.svs.clients[cl], &mut msg)?;

    // send over all the relevant entityState_t
    // and the playerState_t
    SV_WriteSnapshotToClient(st, cl, &mut msg)?;

    // Add any download data if the client is downloading
    let time = st.svs.time;
    let client = &mut st.svs.clients[cl];
    SV_WriteDownloadToClient(time, cl as c_int, client, &mut msg)?;

    // check for overflow
    if msg.overflowed != 0 {
        com_printf!(c!("WARNING: msg overflowed for %s\n"), client.name.as_ptr());
        MSG_Clear(&mut msg);
    }

    SV_SendMessageToClient(&mut msg, time, client)?;
    Ok(())
}

pub(crate) unsafe fn SV_SendClientMessages(st: &mut ServerState) -> ComResult<()> {
    // send a message to each connected client
    for i in 0..maxclients() {
        let time = st.svs.time;
        let cl = &mut st.svs.clients[i];
        if cl.state == 0 {
            continue; // not connected
        }

        if time < cl.nextSnapshotTime {
            continue; // not time yet
        }

        // send additional message fragments if the last message
        // was too large to send at once
        if cl.netchan.unsentFragments != 0 {
            cl.nextSnapshotTime = time
                .wrapping_add(SV_RateMsec(cl, cl.netchan.unsentLength.wrapping_sub(cl.netchan.unsentFragmentStart))?);
            SV_Netchan_TransmitNextFragment(cl)?;
            continue;
        }

        // generate and send a new message
        SV_SendClientSnapshot(st, i)?;
    }
    Ok(())
}
