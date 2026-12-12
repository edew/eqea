//! cl_net_chan.c: the client side of the netchan: the light XOR scrambling
//! of everything after the header (keyed on the challenge, the sequence
//! numbers and the last acknowledged command text), around qcommon's
//! Netchan_Transmit/Netchan_Process.
//!
//! Ported line for line. Found in the C:
//! - CL_Netchan_Encode and CL_Netchan_Decode walk the command string the
//!   key is built from with `index`, resetting it to 0 only when the byte
//!   at `index` is 0. For an empty command the reset is to 0 again, the 0
//!   byte is used and `index` moves on to 1: from there the walk reads the
//!   rest of the 1024-byte slot (old text after the terminator). Every
//!   slot is written with Q_strncpyz, so it always holds a 0 byte and the
//!   walk ends inside it: the port walks the slot and takes a byte past
//!   its end as 0 (where the C would read on into the next slot).
//! - CL_Netchan_Decode declares `string` as `byte *` but assigns it a
//!   `char *` (a warning in the C): the bytes are read unsigned, as in
//!   Encode, so `> 127` is a real test. The port reads `u8`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C is
//! Copyright (C) 1999-2005 Id Software, Inc.

use crate::types::ClState;
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int};

use crate::shared::*;

/// The walk's key step, shared by Encode and Decode: one more byte of the
/// command string folded into `key` for message byte `i`.
fn next_key(key: u8, string: &[c_char], index: &mut usize, i: i64) -> u8 {
    let at = |k: usize| string.get(k).copied().unwrap_or(0) as u8;
    // modify the key with the command text
    if at(*index) == 0 {
        *index = 0;
    }
    let c = at(*index);
    let key = if c > 127 || c == b'%' {
        key ^ ((b'.' as c_int) << (i & 1)) as u8
    } else {
        key ^ ((c as c_int) << (i & 1)) as u8
    };
    *index += 1;
    key
}

/*
==============
CL_Netchan_Encode

    // first 12 bytes of the data are always:
    long serverId;
    long messageAcknowledge;
    long reliableAcknowledge;

==============
*/
pub fn CL_Netchan_Encode(cl: &ClState, msg: &mut msg_t) -> ComResult<()> {
    if msg.cursize <= CL_ENCODE_START {
        return Ok(());
    }

    let srdc = msg.readcount;
    let sbit = msg.bit;
    let soob = msg.oob;

    msg.bit = 0;
    msg.readcount = 0;
    msg.oob = 0;

    let serverId = MSG_ReadLong(msg)?;
    let messageAcknowledge = MSG_ReadLong(msg)?;
    let reliableAcknowledge = MSG_ReadLong(msg)?;

    msg.oob = soob;
    msg.bit = sbit;
    msg.readcount = srdc;

    let string = &cl.clc.serverCommands[(reliableAcknowledge & (MAX_RELIABLE_COMMANDS - 1)) as usize];
    let mut index: usize = 0;
    //
    let mut key = (cl.clc.challenge ^ serverId ^ messageAcknowledge) as u8;
    let mut i = CL_ENCODE_START;
    while i < msg.cursize {
        // modify the key with the last received now acknowledged server command
        key = next_key(key, string, &mut index, i as i64);
        // encode the data with this key
        msg.data[i as usize] ^= key;
        i += 1;
    }
    Ok(())
}

/*
==============
CL_Netchan_Decode

    // first four bytes of the data are always:
    long reliableAcknowledge;

==============
*/
pub fn CL_Netchan_Decode(cl: &ClState, msg: &mut msg_t) -> ComResult<()> {
    let srdc = msg.readcount;
    let sbit = msg.bit;
    let soob = msg.oob;

    msg.oob = 0;

    let reliableAcknowledge = MSG_ReadLong(msg)? as i64;

    msg.oob = soob;
    msg.bit = sbit;
    msg.readcount = srdc;

    let string = &cl.clc.reliableCommands[(reliableAcknowledge & (MAX_RELIABLE_COMMANDS as i64 - 1)) as usize];
    let mut index: usize = 0;
    // xor the client challenge with the netchan sequence number (need something that changes every message)
    let first = [0usize, 1, 2, 3].map(|k| msg.data.get(k).copied().unwrap_or(0));
    let mut key = (cl.clc.challenge ^ LittleLong(c_int::from_ne_bytes(first))) as u8;
    let mut i: i64 = msg.readcount as i64 + CL_DECODE_START as i64;
    while i < msg.cursize as i64 {
        // modify the key with the last sent and with this message acknowledged client command
        key = next_key(key, string, &mut index, i);
        // decode the data with this key
        msg.data[i as usize] ^= key;
        i += 1;
    }
    Ok(())
}

/*
=================
CL_Netchan_TransmitNextFragment
=================
*/
pub fn CL_Netchan_TransmitNextFragment(cl: &mut ClState) -> ComResult<()> {
    Netchan_TransmitNextFragment(&mut cl.clc.netchan)?;
    Ok(())
}

/*
===============
CL_Netchan_Transmit
================
*/
pub fn CL_Netchan_Transmit(cl: &mut ClState, msg: &mut msg_t) -> ComResult<()> {
    MSG_WriteByte(msg, clc_EOF as c_int)?;

    CL_Netchan_Encode(cl, msg)?;
    Netchan_Transmit(&mut cl.clc.netchan, &msg.data[..msg.cursize as usize])?;
    Ok(())
}

/*
=================
CL_Netchan_Process
=================
*/
pub fn CL_Netchan_Process(cl: &mut ClState, msg: &mut msg_t) -> ComResult<c_int> {
    let ret = Netchan_Process(&mut cl.clc.netchan, msg)?;
    if ret == 0 {
        return Ok(QFALSE);
    }
    CL_Netchan_Decode(cl, msg)?;
    cl.newsize = cl.newsize.wrapping_add(msg.cursize);
    Ok(QTRUE)
}
