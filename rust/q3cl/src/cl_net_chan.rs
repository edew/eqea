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
//!   rest of the 1024-byte slot (old text after the terminator) and, if no
//!   0 byte comes, on into the next fields of `clc`. It never leaves `clc`
//!   (at most MAX_MSGLEN bytes from a command slot, and every slot is
//!   followed by more than that in `clientConnection_t`), so the port does
//!   the same walk over the bytes of `clc` (raw pointers from `clc`
//!   itself), with the same results.
//! - CL_Netchan_Decode declares `string` as `byte *` but assigns it a
//!   `char *` (a warning in the C): the bytes are read unsigned, as in
//!   Encode, so `> 127` is a real test. The port reads `u8`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C is
//! Copyright (C) 1999-2005 Id Software, Inc.

use crate::cl_main::{Client, CLIENT};
use q3shared::error::ComResult;
use std::ffi::c_int;

use crate::shared::*;

/// The first byte of `clc.serverCommands[i]` / `clc.reliableCommands[i]`
/// as a pointer with the provenance of all of `clc`, so a walk past the
/// slot (see the module notes) stays a read inside `clc`.
unsafe fn clc_bytes_at(ctx: &mut Client, offset: usize) -> *const u8 {
    (addr_of!(ctx.clc) as *const u8).add(offset)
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
pub unsafe fn CL_Netchan_Encode(ctx: &mut Client, msg: &mut msg_t) -> ComResult<()> {
    let serverId: c_int;
    let messageAcknowledge: c_int;
    let reliableAcknowledge: c_int;
    let mut index: usize;
    let srdc: c_int;
    let sbit: c_int;
    let soob: qboolean;
    let mut key: u8;
    let string: *const u8;

    if (*msg).cursize <= CL_ENCODE_START {
        return Ok(());
    }

    srdc = (*msg).readcount;
    sbit = (*msg).bit;
    soob = (*msg).oob;

    (*msg).bit = 0;
    (*msg).readcount = 0;
    (*msg).oob = 0;

    serverId = MSG_ReadLong(msg)?;
    messageAcknowledge = MSG_ReadLong(msg)?;
    reliableAcknowledge = MSG_ReadLong(msg)?;

    (*msg).oob = soob;
    (*msg).bit = sbit;
    (*msg).readcount = srdc;

    string = clc_bytes_at(
        ctx,
        std::mem::offset_of!(clientConnection_t, serverCommands)
            + (reliableAcknowledge & (MAX_RELIABLE_COMMANDS - 1)) as usize * MAX_STRING_CHARS as usize,
    );
    index = 0;
    //
    key = (ctx.clc.challenge ^ serverId ^ messageAcknowledge) as u8;
    let mut i = CL_ENCODE_START;
    while i < (*msg).cursize {
        // modify the key with the last received now acknowledged server command
        if *string.add(index) == 0 {
            index = 0;
        }
        if *string.add(index) > 127 || *string.add(index) == b'%' {
            key ^= ((b'.' as c_int) << (i & 1)) as u8;
        } else {
            key ^= ((*string.add(index) as c_int) << (i & 1)) as u8;
        }
        index += 1;
        // encode the data with this key
        *(*msg).data.add(i as usize) ^= key;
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
pub unsafe fn CL_Netchan_Decode(ctx: &mut Client, msg: &mut msg_t) -> ComResult<()> {
    let reliableAcknowledge: i64;
    let mut index: usize;
    let mut key: u8;
    let string: *const u8;
    let srdc: c_int;
    let sbit: c_int;
    let soob: qboolean;

    srdc = (*msg).readcount;
    sbit = (*msg).bit;
    soob = (*msg).oob;

    (*msg).oob = 0;

    reliableAcknowledge = MSG_ReadLong(msg)? as i64;

    (*msg).oob = soob;
    (*msg).bit = sbit;
    (*msg).readcount = srdc;

    string = clc_bytes_at(
        ctx,
        std::mem::offset_of!(clientConnection_t, reliableCommands)
            + (reliableAcknowledge & (MAX_RELIABLE_COMMANDS as i64 - 1)) as usize * MAX_STRING_CHARS as usize,
    );
    index = 0;
    // xor the client challenge with the netchan sequence number (need something that changes every message)
    key = (ctx.clc.challenge ^ LittleLong(((*msg).data as *const u32).read_unaligned() as c_int)) as u8;
    let mut i: i64 = (*msg).readcount as i64 + CL_DECODE_START as i64;
    while i < (*msg).cursize as i64 {
        // modify the key with the last sent and with this message acknowledged client command
        if *string.add(index) == 0 {
            index = 0;
        }
        if *string.add(index) > 127 || *string.add(index) == b'%' {
            key ^= ((b'.' as c_int) << (i & 1)) as u8;
        } else {
            key ^= ((*string.add(index) as c_int) << (i & 1)) as u8;
        }
        index += 1;
        // decode the data with this key
        *(*msg).data.add(i as usize) ^= key;
        i += 1;
    }
    Ok(())
}

/*
=================
CL_Netchan_TransmitNextFragment
=================
*/
pub unsafe fn CL_Netchan_TransmitNextFragment(chan: *mut netchan_t) -> ComResult<()> {
    Netchan_TransmitNextFragment(chan)?;
    Ok(())
}

/*
===============
CL_Netchan_Transmit
================
*/
pub unsafe fn CL_Netchan_Transmit(chan: *mut netchan_t, msg: &mut msg_t) -> ComResult<()> {
    netchan_transmit(CLIENT.get(), chan, msg)
}

pub unsafe fn netchan_transmit(ctx: &mut Client, chan: *mut netchan_t, msg: &mut msg_t) -> ComResult<()> {
    MSG_WriteByte(msg, clc_EOF as c_int)?;

    CL_Netchan_Encode(ctx, msg)?;
    Netchan_Transmit(chan, (*msg).cursize, (*msg).data)?;
    Ok(())
}

/*
=================
CL_Netchan_Process
=================
*/
pub unsafe fn CL_Netchan_Process(chan: *mut netchan_t, msg: &mut msg_t) -> ComResult<c_int> {
    Ok(netchan_process(CLIENT.get(), chan, msg)?)
}

pub unsafe fn netchan_process(ctx: &mut Client, chan: *mut netchan_t, msg: &mut msg_t) -> ComResult<c_int> {
    let ret: c_int;

    ret = Netchan_Process(chan, msg)?;
    if ret == 0 {
        return Ok(QFALSE);
    }
    CL_Netchan_Decode(ctx, msg)?;
    ctx.newsize = ctx.newsize.wrapping_add((*msg).cursize);
    Ok(QTRUE)
}
