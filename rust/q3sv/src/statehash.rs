//! The server's per-frame state hash (`com_statehash`): a fixed-hasher
//! (q3core::hash::StateHasher, FNV-1a) digest of what defines the
//! simulation, in a fixed order, each section led by a domain tag.
//!
//! Covered: the level (state, times, restart flags, checksum feed, serverId),
//! every game entity below `num_entities` (entityState_t and the shared
//! part, with the svEntity's baseline and areas), every game client's
//! playerState_t, the configstrings, and each client slot's connection
//! state (usercmd stream, reliable command ring, netchan sequences and
//! fragments, snapshot timing, the 32 snapshot frames).
//!
//! Left out: pointers, handles and anything allocation-shaped (`gvm`,
//! `download` handle, world sector links, `netchan_queue_ready`), network
//! addresses and the random challenge / qport (the replay does not
//! reproduce them), the master list, rcon's `lasttime`, and caches
//! (`clusternums`, `snapshotCounter`, `lastCluster`, which only the
//! snapshot builder reads), download buffers' contents (only their
//! counters) and `entityString` (fixed by the map).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3core::hash::StateHasher;
use q3types::*;
use q3zero::{Pack, PackExt};

use crate::state::{Client, ServerState, SvState};

const TAG_LEVEL: u32 = 0x5356_4c56; // "SVLV"
const TAG_ENT: u32 = 0x5356_454e; // "SVEN"
const TAG_PS: u32 = 0x5356_5053; // "SVPS"
const TAG_CS: u32 = 0x5356_4353; // "SVCS"
const TAG_CL: u32 = 0x5356_434c; // "SVCL"

fn pack<T: Pack>(h: &mut StateHasher, v: &T, buf: &mut Vec<u8>) {
    buf.clear();
    buf.resize(T::SIZE, 0);
    v.store(buf);
    h.bytes(buf);
}

/// A C string held in a char buffer: up to its NUL, length first.
fn cstr(h: &mut StateHasher, b: &[std::ffi::c_char]) {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    h.u32(n as u32);
    for &c in &b[..n] {
        h.u8(c as u8);
    }
}

fn client(h: &mut StateHasher, i: usize, c: &Client, buf: &mut Vec<u8>) {
    h.u32(TAG_CL);
    h.u32(i as u32);
    h.u32(c.state);
    if c.state == CS_FREE {
        return;
    }
    cstr(h, &c.userinfo);
    cstr(h, &c.name);
    h.i32(c.reliableSequence);
    h.i32(c.reliableAcknowledge);
    // the commands still in the ring (sent or not, not yet acknowledged)
    let (first, last) = (c.reliableAcknowledge.wrapping_add(1), c.reliableSequence);
    let mut s = first;
    let mut n = 0;
    while s.wrapping_sub(last) as i32 <= 0 && n < MAX_RELIABLE_COMMANDS {
        cstr(h, &c.reliableCommands[(s & (MAX_RELIABLE_COMMANDS - 1)) as usize]);
        s = s.wrapping_add(1);
        n += 1;
    }
    h.i32(c.messageAcknowledge);
    h.i32(c.gamestateMessageNum);
    pack(h, &c.lastUsercmd, buf);
    h.i32(c.lastClientCommand);
    cstr(h, &c.lastClientCommandString);
    h.i32(c.gentity.map_or(-1, |e| e as i32));
    cstr(h, &c.downloadName);
    for v in [
        c.downloadSize, c.downloadCount, c.downloadClientBlock, c.downloadCurrentBlock, c.downloadXmitBlock,
        c.downloadEOF as i32, c.downloadSendTime,
    ] {
        h.i32(v);
    }
    h.i32s(&c.downloadBlockSize);
    for v in [
        c.deltaMessage, c.nextReliableTime, c.lastPacketTime, c.lastConnectTime, c.nextSnapshotTime,
        c.rateDelayed as i32, c.timeoutCount, c.ping, c.rate, c.snapshotMsec, c.pureAuthentic as i32, c.gotCP as i32,
    ] {
        h.i32(v);
    }
    let nc = &c.netchan;
    for v in [
        nc.dropped, nc.incomingSequence, nc.outgoingSequence, nc.fragmentSequence, nc.fragmentLength,
        nc.unsentFragments as i32, nc.unsentFragmentStart, nc.unsentLength,
    ] {
        h.i32(v);
    }
    h.bytes(&nc.fragmentBuffer);
    h.bytes(&nc.unsentBuffer);
    h.u32(c.netchan_queue.len() as u32);
    for m in &c.netchan_queue {
        h.u32(m.len() as u32);
        h.bytes(m);
    }
    for f in &c.frames {
        h.i32(f.areabytes);
        h.bytes(&f.areabits);
        pack(h, &f.ps, buf);
        for v in [f.num_entities, f.first_entity, f.messageSent, f.messageAcked, f.messageSize] {
            h.i32(v);
        }
    }
}

/// The hash of the server's state; 0 when no map is loaded.
pub fn state_hash(sv: &ServerState) -> u64 {
    if sv.sv.state == SvState::Dead {
        return 0;
    }
    let mut h = StateHasher::new();
    let mut buf = Vec::with_capacity(1024);

    h.u32(TAG_LEVEL);
    h.u32(sv.sv.state as u32);
    h.u8(sv.sv.restarting as u8);
    h.i32(sv.sv.serverId);
    h.i32(sv.sv.restartedServerId);
    h.i32(sv.sv.checksumFeed);
    h.i32(sv.sv.checksumFeedServerId);
    h.i32(sv.sv.snapshotCounter);
    h.i32(sv.sv.timeResidual);
    h.i32(sv.sv.restartTime);
    h.i32(sv.svs.time);
    h.i32(sv.svs.snapFlagServerBit);
    h.i32(sv.svs.nextSnapshotEntities);
    h.i32(sv.sv.num_entities);

    h.u32(TAG_ENT);
    let n = (sv.sv.num_entities.max(0) as usize).min(sv.sv.gentities.len());
    for i in 0..n {
        let e = sv.gentity(i as i32);
        h.u32(i as u32);
        pack(&mut h, &e.s, &mut buf);
        let r = &e.r;
        for v in [r.linked as i32, r.svFlags, r.singleClient, r.bmodel as i32, r.contents, r.ownerNum] {
            h.i32(v);
        }
        for v in [&r.mins, &r.maxs, &r.absmin, &r.absmax, &r.currentOrigin, &r.currentAngles] {
            h.f32s(&v[..]);
        }
        if let Some(se) = sv.sv.svEntities.get(i) {
            pack(&mut h, &se.baseline, &mut buf);
            h.i32(se.numClusters);
            h.i32(se.areanum);
            h.i32(se.areanum2);
        }
    }

    h.u32(TAG_PS);
    for i in 0..sv.sv.gameClients.len().min(sv.svs.clients.len()) {
        h.u32(i as u32);
        pack(&mut h, &sv.game_client(i as i32), &mut buf);
    }

    h.u32(TAG_CS);
    for (i, s) in sv.sv.configstrings.iter().enumerate() {
        if let Some(s) = s {
            h.u32(i as u32);
            h.u32(s.as_bytes().len() as u32);
            h.bytes(s.as_bytes());
        }
    }

    for (i, c) in sv.svs.clients.iter().enumerate() {
        client(&mut h, i, c, &mut buf);
    }
    h.finish()
}

/// The server's state as named fields (`com_statehash 2`): the level, the
/// game's entities and player states as the game left them, the
/// configstrings, and each connected client's slot.
pub fn state_dump(sv: &ServerState) -> Vec<(String, String)> {
    use q3core::dump::flatten;
    let mut out = Vec::new();
    if sv.sv.state == SvState::Dead {
        return out;
    }
    let mut put = |k: &str, v: &dyn std::fmt::Debug| out.push((k.to_owned(), format!("{v:?}")));
    put("level.state", &(sv.sv.state as u32));
    put("level.serverId", &sv.sv.serverId);
    put("level.snapshotCounter", &sv.sv.snapshotCounter);
    put("level.timeResidual", &sv.sv.timeResidual);
    put("level.time", &sv.svs.time);
    put("level.num_entities", &sv.sv.num_entities);
    let n = (sv.sv.num_entities.max(0) as usize).min(sv.sv.gentities.len());
    for i in 0..n {
        let e = sv.gentity(i as i32);
        // an all-zero record is a free slot: no lines
        if e.s.eType != 0 || e.s.number != 0 || e.r.linked != 0 || e.s.modelindex != 0 || e.r.contents != 0 {
            flatten(&format!("ent[{i}]"), &e, &mut out);
        }
        if let Some(se) = sv.sv.svEntities.get(i) {
            if se.baseline.number != 0 {
                flatten(&format!("baseline[{i}]"), &se.baseline, &mut out);
            }
        }
    }
    for i in 0..sv.sv.gameClients.len().min(sv.svs.clients.len()) {
        flatten(&format!("ps[{i}]"), &sv.game_client(i as i32), &mut out);
    }
    for (i, c) in sv.svs.clients.iter().enumerate() {
        if c.state == CS_FREE {
            continue;
        }
        let mut put = |k: &str, v: &dyn std::fmt::Debug| out.push((format!("client[{i}].{k}"), format!("{v:?}")));
        put("state", &c.state);
        put("name", &cstr_string(&c.name));
        put("userinfo", &cstr_string(&c.userinfo));
        put("lastUsercmd", &c.lastUsercmd);
        put("reliableSequence", &c.reliableSequence);
        put("deltaMessage", &c.deltaMessage);
        put("rate", &c.rate);
        put("reliableAcknowledge", &c.reliableAcknowledge);
        let (first, last) = (c.reliableAcknowledge.wrapping_add(1), c.reliableSequence);
        let mut q = first;
        let mut n = 0;
        while q.wrapping_sub(last) as i32 <= 0 && n < MAX_RELIABLE_COMMANDS {
            let t = cstr_string(&c.reliableCommands[(q & (MAX_RELIABLE_COMMANDS - 1)) as usize]);
            put(&format!("reliableCommand[{q}]"), &t);
            q = q.wrapping_add(1);
            n += 1;
        }
        put("lastClientCommand", &c.lastClientCommand);
        put("lastClientCommandString", &cstr_string(&c.lastClientCommandString));
        put("messageAcknowledge", &c.messageAcknowledge);
        put("gamestateMessageNum", &c.gamestateMessageNum);
        put("nextSnapshotTime", &c.nextSnapshotTime);
        put("nextReliableTime", &c.nextReliableTime);
        put("ping", &c.ping);
        put("snapshotMsec", &c.snapshotMsec);
        put("timeoutCount", &c.timeoutCount);
        put("pureAuthentic", &(c.pureAuthentic as i32));
        put("downloadName", &cstr_string(&c.downloadName));
        let nc = &c.netchan;
        put("netchan.dropped", &nc.dropped);
        put("netchan.incomingSequence", &nc.incomingSequence);
        put("netchan.outgoingSequence", &nc.outgoingSequence);
        put("netchan.unsentFragments", &(nc.unsentFragments as i32));
        put("netchan.unsentLength", &nc.unsentLength);
        put("netchan_queue.len", &c.netchan_queue.len());
        for (k, f) in c.frames.iter().enumerate() {
            put(&format!("frame[{k}]"), &(f.areabytes, f.num_entities, f.first_entity, f.messageSent, f.messageAcked, f.messageSize));
        }
    }
    for (i, s) in sv.sv.configstrings.iter().enumerate() {
        if let Some(s) = s {
            out.push((format!("configstring[{i}]"), format!("{:?}", String::from_utf8_lossy(s.as_bytes()))));
        }
    }
    out
}

fn cstr_string(b: &[std::ffi::c_char]) -> String {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    b[..n].iter().map(|&c| c as u8 as char).collect()
}
