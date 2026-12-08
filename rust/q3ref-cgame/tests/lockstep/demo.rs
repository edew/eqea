//! A protocol 68 demo (demos/*.dm_68, as cl_main.c records them) decoded into
//! what the client keeps: the gamestate (configstrings, baselines, client
//! number), the server commands, and every snapshot whole (the delta
//! compression undone, as cl_parse.c's CL_ParseSnapshot and
//! CL_ParsePacketEntities do), with qcommon's msg.c for the bit stream.

#![allow(dead_code)]

use std::collections::HashMap;
use std::ffi::{c_char, CStr};

use crate::walk::base as g;
use qcommon::msg as m;
use qcommon::sys;

pub const MAX_CONFIGSTRINGS: usize = 1024;
pub const MAX_GENTITIES: usize = 1024;
const GENTITYNUM_BITS: i32 = 10;
const PACKET_BACKUP: i32 = 32;
const MAX_PARSE_ENTITIES: i32 = 2048;

// svc_ops_e
const SVC_NOP: i32 = 1;
const SVC_GAMESTATE: i32 = 2;
const SVC_CONFIGSTRING: i32 = 3;
const SVC_BASELINE: i32 = 4;
const SVC_SERVERCOMMAND: i32 = 5;
const SVC_DOWNLOAD: i32 = 6;
const SVC_SNAPSHOT: i32 = 7;
const SVC_EOF: i32 = 8;

#[derive(Clone)]
pub struct GameState {
    pub cs: Vec<Vec<u8>>,
    pub baselines: Vec<g::entityState_s>,
    pub client_num: i32,
    pub checksum_feed: i32,
    /// clc.serverCommandSequence at the gamestate
    pub command_seq: i32,
}

#[derive(Clone)]
pub struct Snap {
    pub message_num: i32,
    pub delta_num: i32,
    pub server_time: i32,
    pub snap_flags: i32,
    pub areamask: [u8; 32],
    pub ps: g::playerState_s,
    pub ents: Vec<g::entityState_s>,
    /// clc.serverCommandSequence when it was parsed
    pub command_seq: i32,
}

/// One message of the demo: what it carried, in order.
#[derive(Clone)]
pub enum Item {
    GameState(Box<GameState>),
    Command(i32, Vec<u8>),
    Snap(Box<Snap>),
}

#[derive(Clone)]
pub struct Message {
    pub seq: i32,
    pub items: Vec<Item>,
}

pub struct Demo {
    pub messages: Vec<Message>,
}

unsafe fn conv<A: Copy, B: Copy>(a: &A) -> B {
    assert_eq!(std::mem::size_of::<A>(), std::mem::size_of::<B>());
    std::mem::transmute_copy(a)
}

unsafe fn read_string(msg: *mut sys::msg_t, big: bool) -> Vec<u8> {
    let p = if big { m::MSG_ReadBigString(msg) } else { m::MSG_ReadString(msg) };
    CStr::from_ptr(p as *const c_char).to_bytes().to_vec()
}

/// Decodes a whole demo file.
pub fn parse(bytes: &[u8]) -> Result<Demo, String> {
    unsafe { parse_inner(bytes) }
}

unsafe fn parse_inner(bytes: &[u8]) -> Result<Demo, String> {
    let mut messages = Vec::new();
    let mut pos = 0usize;
    let mut command_seq = 0i32;
    let mut baselines: Vec<g::entityState_s> = vec![std::mem::zeroed(); MAX_GENTITIES];
    // valid snapshots by message number, for the deltas
    let mut frames: HashMap<i32, Snap> = HashMap::new();
    let mut latest = -1;
    let rd = |pos: usize| -> Option<i32> { bytes.get(pos..pos + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap())) };
    loop {
        let Some(seq) = rd(pos) else { break };
        let Some(len) = rd(pos + 4) else { break };
        pos += 8;
        if len == -1 {
            break;
        }
        if len < 0 || len as usize > 16384 || pos + len as usize > bytes.len() {
            return Err(format!("bad message length {len} at {pos}"));
        }
        let mut data = vec![0u8; 16384];
        data[..len as usize].copy_from_slice(&bytes[pos..pos + len as usize]);
        pos += len as usize;
        let mut msg: sys::msg_t = std::mem::zeroed();
        m::MSG_Init(&mut msg, data.as_mut_ptr(), data.len() as i32);
        msg.cursize = len;
        msg.readcount = 0;
        m::MSG_Bitstream(&mut msg);
        let _reliable_ack = m::MSG_ReadLong(&mut msg);
        let mut items = Vec::new();
        loop {
            if msg.readcount > msg.cursize {
                return Err(format!("message {seq}: read past the end"));
            }
            let cmd = m::MSG_ReadByte(&mut msg);
            if cmd == SVC_EOF {
                break;
            }
            match cmd {
                SVC_NOP => {}
                SVC_SERVERCOMMAND => {
                    let s = m::MSG_ReadLong(&mut msg);
                    let text = read_string(&mut msg, false);
                    if command_seq >= s {
                        continue;
                    }
                    command_seq = s;
                    items.push(Item::Command(s, text));
                }
                SVC_GAMESTATE => {
                    command_seq = m::MSG_ReadLong(&mut msg);
                    let mut cs = vec![Vec::new(); MAX_CONFIGSTRINGS];
                    loop {
                        let c = m::MSG_ReadByte(&mut msg);
                        if c == SVC_EOF {
                            break;
                        }
                        if c == SVC_CONFIGSTRING {
                            let i = m::MSG_ReadShort(&mut msg);
                            if i < 0 || i as usize >= MAX_CONFIGSTRINGS {
                                return Err("configstring > MAX_CONFIGSTRINGS".into());
                            }
                            cs[i as usize] = read_string(&mut msg, true);
                        } else if c == SVC_BASELINE {
                            let n = m::MSG_ReadBits(&mut msg, GENTITYNUM_BITS);
                            if n < 0 || n as usize >= MAX_GENTITIES {
                                return Err(format!("baseline number out of range: {n}"));
                            }
                            let mut null: sys::entityState_t = std::mem::zeroed();
                            let mut to: sys::entityState_t = std::mem::zeroed();
                            m::MSG_ReadDeltaEntity(&mut msg, &mut null, &mut to, n);
                            baselines[n as usize] = conv(&to);
                        } else {
                            return Err(format!("CL_ParseGamestate: bad command byte {c}"));
                        }
                    }
                    let client_num = m::MSG_ReadLong(&mut msg);
                    let checksum_feed = m::MSG_ReadLong(&mut msg);
                    frames.clear();
                    latest = -1;
                    items.push(Item::GameState(Box::new(GameState {
                        cs,
                        baselines: baselines.clone(),
                        client_num,
                        checksum_feed,
                        command_seq,
                    })));
                }
                SVC_SNAPSHOT => {
                    let server_time = m::MSG_ReadLong(&mut msg);
                    let d = m::MSG_ReadByte(&mut msg);
                    let delta_num = if d == 0 { -1 } else { seq - d };
                    let snap_flags = m::MSG_ReadByte(&mut msg);
                    let mut valid = false;
                    let old = if delta_num <= 0 {
                        valid = true;
                        None
                    } else {
                        match frames.get(&delta_num) {
                            Some(o) if seq - delta_num < PACKET_BACKUP => {
                                valid = true;
                                Some(o.clone())
                            }
                            _ => None,
                        }
                    };
                    let mut areamask = [0u8; 32];
                    let alen = m::MSG_ReadByte(&mut msg);
                    if alen as usize > 32 {
                        return Err("areamask too long".into());
                    }
                    m::MSG_ReadData(&mut msg, areamask.as_mut_ptr() as *mut _, alen);
                    let mut ps: sys::playerState_t = std::mem::zeroed();
                    match &old {
                        Some(o) => {
                            let mut from: sys::playerState_t = conv(&o.ps);
                            m::MSG_ReadDeltaPlayerstate(&mut msg, &mut from, &mut ps);
                        }
                        None => m::MSG_ReadDeltaPlayerstate(&mut msg, std::ptr::null_mut(), &mut ps),
                    }
                    // CL_ParsePacketEntities
                    let olds: &[g::entityState_s] = old.as_ref().map(|o| &o.ents[..]).unwrap_or(&[]);
                    let mut ents: Vec<g::entityState_s> = Vec::new();
                    let mut oi = 0usize;
                    let oldnum = |oi: usize| -> i32 { olds.get(oi).map(|e| e.number).unwrap_or(99999) };
                    let delta = |from: &g::entityState_s, num: i32, msg: &mut sys::msg_t, ents: &mut Vec<g::entityState_s>| {
                        let mut f: sys::entityState_t = conv(from);
                        let mut to: sys::entityState_t = std::mem::zeroed();
                        m::MSG_ReadDeltaEntity(msg, &mut f, &mut to, num);
                        if to.number != (MAX_GENTITIES - 1) as i32 {
                            ents.push(conv(&to));
                        }
                    };
                    loop {
                        let newnum = m::MSG_ReadBits(&mut msg, GENTITYNUM_BITS);
                        if newnum == (MAX_GENTITIES - 1) as i32 {
                            break;
                        }
                        if msg.readcount > msg.cursize {
                            return Err("CL_ParsePacketEntities: end of message".into());
                        }
                        while oldnum(oi) < newnum {
                            ents.push(olds[oi]);
                            oi += 1;
                        }
                        if oldnum(oi) == newnum {
                            delta(&olds[oi], newnum, &mut msg, &mut ents);
                            oi += 1;
                            continue;
                        }
                        if oldnum(oi) > newnum {
                            let b = baselines[newnum as usize];
                            delta(&b, newnum, &mut msg, &mut ents);
                        }
                    }
                    while oldnum(oi) != 99999 {
                        ents.push(olds[oi]);
                        oi += 1;
                    }
                    if !valid {
                        continue;
                    }
                    if ents.len() as i32 > MAX_PARSE_ENTITIES {
                        return Err("too many entities".into());
                    }
                    let s = Snap {
                        message_num: seq,
                        delta_num,
                        server_time,
                        snap_flags,
                        areamask,
                        ps: conv(&ps),
                        ents,
                        command_seq,
                    };
                    frames.retain(|&k, _| seq - k < PACKET_BACKUP);
                    frames.insert(seq, s.clone());
                    latest = seq;
                    items.push(Item::Snap(Box::new(s)));
                }
                SVC_DOWNLOAD => return Err("svc_download in a demo".into()),
                _ => return Err(format!("message {seq}: illegible server message {cmd}")),
            }
        }
        let _ = latest;
        messages.push(Message { seq, items });
    }
    Ok(Demo { messages })
}
