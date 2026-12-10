//! sv_net_chan.c: the server side of the netchan. Outgoing messages are
//! xor-encoded with a key from the client's challenge, the outgoing
//! sequence and the client's last command string; incoming ones are
//! decoded with the server id, the acknowledges and the last reliable
//! command the client acknowledged. A message sent while fragments of the
//! previous one are still going out is queued (the client's
//! `netchan_queue`, in place of the C's Z_Malloc'd netchan_buffer_t list)
//! and sent, encoded, after the last fragment.
//!
//! Nothing here is undefined in the C: both key strings are NUL-terminated
//! inside their arrays (Q_strncpyz), so `index` wraps to 0 before leaving
//! them, and `reliableAcknowledge & (MAX_RELIABLE_COMMANDS-1)` is in range
//! for any int.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::com_err;
use q3shared::error::ComResult;
use std::ffi::c_int;

use q3shared::c;
use qcommon::msg::{MSG_Copy, MSG_ReadLong, MSG_WriteByte};
use qcommon::net_chan::{Netchan_Process, Netchan_Transmit, Netchan_TransmitNextFragment};

use crate::state::{Client, QueuedMsg};
use q3types::*;

/// The key step both directions use: `string[index] > 127 || == '%'`
/// counts as '.'.
#[inline]
fn key_step(key: u8, ch: u8, i: c_int) -> u8 {
    if ch > 127 || ch == b'%' {
        key ^ ((b'.' as c_int) << (i & 1)) as u8
    } else {
        key ^ ((ch as c_int) << (i & 1)) as u8
    }
}

/// first four bytes of the data are always:
///     long reliableAcknowledge;
pub unsafe fn SV_Netchan_Encode(client: &client_t, msg: &mut msg_t) -> ComResult<()> {
    if msg.cursize < SV_ENCODE_START {
        return Ok(());
    }

    let srdc = msg.readcount;
    let sbit = msg.bit;
    let soob = msg.oob;

    msg.bit = 0;
    msg.readcount = 0;
    msg.oob = 0;

    let _reliableAcknowledge = MSG_ReadLong(msg)?;

    msg.oob = soob;
    msg.bit = sbit;
    msg.readcount = srdc;

    let string = client.lastClientCommandString.as_ptr() as *const u8;
    let mut index: isize = 0;
    // xor the client challenge with the netchan sequence number
    let mut key = (client.challenge ^ client.netchan.outgoingSequence) as u8;
    let mut i = SV_ENCODE_START;
    while i < msg.cursize {
        // modify the key with the last received and with this message acknowledged client command
        if *string.offset(index) == 0 {
            index = 0;
        }
        key = key_step(key, *string.offset(index), i);
        index += 1;
        // encode the data with this key
        *msg.data.offset(i as isize) ^= key;
        i += 1;
    }
    Ok(())
}

/// first 12 bytes of the data are always:
///     long serverId;
///     long messageAcknowledge;
///     long reliableAcknowledge;
pub unsafe fn SV_Netchan_Decode(client: &client_t, msg: &mut msg_t) -> ComResult<()> {
    let srdc = msg.readcount;
    let sbit = msg.bit;
    let soob = msg.oob;

    msg.oob = 0;

    let serverId = MSG_ReadLong(msg)?;
    let messageAcknowledge = MSG_ReadLong(msg)?;
    let reliableAcknowledge = MSG_ReadLong(msg)?;

    msg.oob = soob;
    msg.bit = sbit;
    msg.readcount = srdc;

    let string =
        client.reliableCommands[(reliableAcknowledge & (MAX_RELIABLE_COMMANDS - 1)) as usize].as_ptr() as *const u8;
    let mut index: isize = 0;
    //
    let mut key = (client.challenge ^ serverId ^ messageAcknowledge) as u8;
    let mut i = msg.readcount.wrapping_add(SV_DECODE_START);
    while i < msg.cursize {
        // modify the key with the last sent and acknowledged server command
        if *string.offset(index) == 0 {
            index = 0;
        }
        key = key_step(key, *string.offset(index), i);
        index += 1;
        // decode the data with this key
        *msg.data.offset(i as isize) ^= key;
        i += 1;
    }
    Ok(())
}

pub unsafe fn SV_Netchan_TransmitNextFragment(client: &mut Client) -> ComResult<()> {
    Netchan_TransmitNextFragment(&mut client.cl.netchan)?;
    if client.netchan.unsentFragments == 0 {
        // make sure the netchan queue has been properly initialized (you never know)
        if !client.netchan_queue_ready {
            return com_err!(
                ERR_DROP as c_int,
                c!("netchan queue is not properly initialized in SV_Netchan_TransmitNextFragment\n"),
            );
        }
        // the last fragment was transmitted, check wether we have queued messages
        if let Some(mut netbuf) = client.netchan_queue.pop_front() {
            com_dprintf!(c!("#462 Netchan_TransmitNextFragment: popping a queued message for transmit\n"));
            netbuf.msg.data = netbuf.buf.as_mut_ptr();
            SV_Netchan_Encode(client, &mut netbuf.msg)?;
            Netchan_Transmit(&mut client.cl.netchan, netbuf.msg.cursize, netbuf.msg.data)?;
            // popped from the queue
            if client.netchan_queue.is_empty() {
                com_dprintf!(c!("#462 Netchan_TransmitNextFragment: emptied queue\n"));
            } else {
                com_dprintf!(c!("#462 Netchan_TransmitNextFragment: remaining queued message\n"));
            }
        }
    }
    Ok(())
}

/// TTimo
/// https://zerowing.idsoftware.com/bugzilla/show_bug.cgi?id=462
/// if there are some unsent fragments (which may happen if the snapshots
/// and the gamestate are fragmenting, and collide on send for instance)
/// then buffer them and make sure they get sent in correct order
pub unsafe fn SV_Netchan_Transmit(client: &mut Client, msg: &mut msg_t) -> ComResult<()> {
    //int length, const byte *data ) {
    MSG_WriteByte(msg, svc_EOF as c_int)?;
    if client.netchan.unsentFragments != 0 {
        com_dprintf!(c!("#462 SV_Netchan_Transmit: unsent fragments, stacked\n"));
        // store the msg, we can't store it encoded, as the encoding depends on stuff we still have to finish sending
        let mut netbuf = QueuedMsg { msg: std::mem::zeroed(), buf: vec![0; MAX_MSGLEN as usize] };
        MSG_Copy(&mut netbuf.msg, netbuf.buf.as_mut_ptr(), MAX_MSGLEN, msg)?;
        // insert it in the queue, the message will be encoded and sent later
        client.netchan_queue.push_back(netbuf);
        // emit the next fragment of the current message for now
        Netchan_TransmitNextFragment(&mut client.cl.netchan)?;
    } else {
        SV_Netchan_Encode(client, msg)?;
        Netchan_Transmit(&mut client.cl.netchan, msg.cursize, msg.data)?;
    }
    Ok(())
}

pub unsafe fn SV_Netchan_Process(client: &mut Client, msg: &mut msg_t) -> ComResult<c_int> {
    let ret = Netchan_Process(&mut client.cl.netchan, msg)?;
    if ret == 0 {
        return Ok(0);
    }
    SV_Netchan_Decode(client, msg)?;
    Ok(1)
}
