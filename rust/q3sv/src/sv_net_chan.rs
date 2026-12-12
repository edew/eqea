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

use qcommon::msg::{MSG_ReadLong, MSG_WriteByte};
use qcommon::net_chan::{Netchan_Process, Netchan_Transmit, Netchan_TransmitNextFragment};

use crate::state::Client;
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
pub fn SV_Netchan_Encode(client: &Client, msg: &mut msg_t) -> ComResult<()> {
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

    let string = &client.lastClientCommandString;
    let mut index: usize = 0;
    // xor the client challenge with the netchan sequence number
    let mut key = (client.challenge ^ client.netchan.outgoingSequence) as u8;
    let mut i = SV_ENCODE_START;
    while i < msg.cursize {
        // modify the key with the last received and with this message acknowledged client command
        if string[index] == 0 {
            index = 0;
        }
        key = key_step(key, string[index] as u8, i);
        index += 1;
        // encode the data with this key
        msg.data[i as usize] ^= key;
        i += 1;
    }
    Ok(())
}

/// first 12 bytes of the data are always:
///     long serverId;
///     long messageAcknowledge;
///     long reliableAcknowledge;
pub fn SV_Netchan_Decode(client: &Client, msg: &mut msg_t) -> ComResult<()> {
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

    let string = &client.reliableCommands[(reliableAcknowledge & (MAX_RELIABLE_COMMANDS - 1)) as usize];
    let mut index: usize = 0;
    //
    let mut key = (client.challenge ^ serverId ^ messageAcknowledge) as u8;
    let mut i = msg.readcount.wrapping_add(SV_DECODE_START);
    while i < msg.cursize {
        // modify the key with the last sent and acknowledged server command
        if string[index] == 0 {
            index = 0;
        }
        key = key_step(key, string[index] as u8, i);
        index += 1;
        // decode the data with this key
        msg.data[i as usize] ^= key;
        i += 1;
    }
    Ok(())
}

pub fn SV_Netchan_TransmitNextFragment(client: &mut Client) -> ComResult<()> {
    Netchan_TransmitNextFragment(&mut client.netchan)?;
    if client.netchan.unsentFragments == 0 {
        // make sure the netchan queue has been properly initialized (you never know)
        if !client.netchan_queue_ready {
            return com_err!(
                ERR_DROP as c_int,
                c"netchan queue is not properly initialized in SV_Netchan_TransmitNextFragment\n".as_ptr(),
            );
        }
        // the last fragment was transmitted, check wether we have queued messages
        if let Some(queued) = client.netchan_queue.pop_front() {
            com_dprintf!(c"#462 Netchan_TransmitNextFragment: popping a queued message for transmit\n".as_ptr());
            let mut netbuf = msg_t::from_bytes(&queued, MAX_MSGLEN);
            SV_Netchan_Encode(client, &mut netbuf)?;
            Netchan_Transmit(&mut client.netchan, netbuf.bytes())?;
            // popped from the queue
            if client.netchan_queue.is_empty() {
                com_dprintf!(c"#462 Netchan_TransmitNextFragment: emptied queue\n".as_ptr());
            } else {
                com_dprintf!(c"#462 Netchan_TransmitNextFragment: remaining queued message\n".as_ptr());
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
pub fn SV_Netchan_Transmit(client: &mut Client, msg: &mut msg_t) -> ComResult<()> {
    //int length, const byte *data ) {
    MSG_WriteByte(msg, svc_EOF as c_int)?;
    if client.netchan.unsentFragments != 0 {
        com_dprintf!(c"#462 SV_Netchan_Transmit: unsent fragments, stacked\n".as_ptr());
        // store the msg, we can't store it encoded, as the encoding depends on stuff we still have to finish sending
        // insert it in the queue, the message will be encoded and sent later
        client.netchan_queue.push_back(msg.bytes().to_vec());
        // emit the next fragment of the current message for now
        Netchan_TransmitNextFragment(&mut client.netchan)?;
    } else {
        SV_Netchan_Encode(client, msg)?;
        Netchan_Transmit(&mut client.netchan, msg.bytes())?;
    }
    Ok(())
}

pub fn SV_Netchan_Process(client: &mut Client, msg: &mut msg_t) -> ComResult<c_int> {
    let ret = Netchan_Process(&mut client.netchan, msg)?;
    if ret == 0 {
        return Ok(0);
    }
    SV_Netchan_Decode(client, msg)?;
    Ok(1)
}
