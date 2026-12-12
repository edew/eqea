//! net_chan.c: the network channel (sequencing, fragmentation, out-of-band
//! messages), address comparison and the loopback buffers.
//!
//! Ported line for line. Differences from the C, at bounds it overruns:
//! - NET_OutOfBandPrint formats with vsnprintf into its MAX_MSGLEN buffer
//!   (the C uses vsprintf).
//! - NET_OutOfBandData refuses a length that does not fit its
//!   2*MAX_MSGLEN buffer (the C copies past it), and NET_SendLoopPacket a
//!   length over MAX_PACKETLEN (the C copies past the loopback message).
//! - NET_GetLoopPacket copies at most net_message->maxsize bytes, and of
//!   a packet longer than a loopback message (MAX_PACKETLEN) only what the
//!   message held (the C reads on past it, into the next message).
//! - Netchan_Process copies a reassembled message to msg->data + 4 after
//!   checking it against msg->maxsize alone, so up to 4 bytes past the
//!   buffer; the copy here stops at msg->maxsize - 4 bytes.
//!
//!
//! The state (the address string NET_AdrToString returns, the loopback
//! queues) is [`NetState`] in one [`Global`]. The C's loopback ring of 16
//! messages per socket, read from `get` and written at `send` with `get`
//! catching up to `send - 16`, is a queue of at most 16 messages that
//! drops the oldest.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

use q3shared::com_err;
use q3shared::cvar::CvarCell;
use q3shared::error::ComResult;
use q3shared::global::Global;
use q3shared::libc::c_atoi;
use q3shared::q_shared::{com_printf, ShortSwap};
use std::collections::VecDeque;
use std::ffi::{c_int, CStr, CString};

use crate::common::ERR_DROP;
use crate::cvar::Cvar_Get;
use crate::huffman::Huff_Compress;
use crate::msg::*;
use crate::sys::{msg_t, netadr_t, netchan_t};

/*

packet header
-------------
4	outgoing sequence.  high bit will be set if this is a fragmented message
[2	qport (only for client to server)]
[2	fragment start byte]
[2	fragment length. if < FRAGMENT_SIZE, this is the last fragment]

if the sequence number is -1, the packet should be handled as an out-of-band
message instead of as part of a netcon.

All fragments will have the same sequence numbers.

The qport field is a workaround for bad address translating routers that
sometimes remap the client's source port on a packet during gameplay.

If the base part of the net address matches and the qport matches, then the
channel matches even if the IP port differs.  The IP port should be updated
to the new value before sending out any replies.

*/

/// max size of a network packet
const MAX_PACKETLEN: usize = 1400;
const FRAGMENT_SIZE: c_int = MAX_PACKETLEN as c_int - 100;
const FRAGMENT_BIT: c_int = 1 << 31;
const MAX_MSGLEN: usize = 16384;
const MAX_STRING_CHARS: usize = 1024;
const PORT_SERVER: c_int = 27960;
const CVAR_INIT: c_int = 16;
const CVAR_TEMP: c_int = 256;

pub const NA_BOT: u32 = 0;
pub const NA_BAD: u32 = 1;
pub const NA_LOOPBACK: u32 = 2;
pub const NA_BROADCAST: u32 = 3;
pub const NA_IP: u32 = 4;

pub const NS_CLIENT: u32 = 0;
pub const NS_SERVER: u32 = 1;

pub static showpackets: CvarCell = CvarCell::new();
pub static showdrop: CvarCell = CvarCell::new();
pub static qport: CvarCell = CvarCell::new();

fn netsrc(sock: u32) -> &'static CStr {
    if sock & 1 == 0 {
        c"client"
    } else {
        c"server"
    }
}

#[inline]
fn big_short(s: i16) -> i16 {
    ShortSwap(s)
}

pub fn Netchan_Init(mut port: c_int) -> ComResult<()> {
    port &= 0xffff;
    showpackets.set(Some(Cvar_Get(c"showpackets", c"0", CVAR_TEMP)?));
    showdrop.set(Some(Cvar_Get(c"showdrop", c"0", CVAR_TEMP)?));
    qport.set(Some(Cvar_Get(c"net_qport", &q3shared::va!(c"%i", port), CVAR_INIT)?));
    Ok(())
}

/// called to open a channel to a remote system
pub fn Netchan_Setup(sock: u32, chan: &mut netchan_t, adr: netadr_t, qport_: c_int) {
    *chan = netchan_t::default();
    chan.sock = sock;
    chan.remoteAddress = adr;
    chan.qport = qport_;
    chan.incomingSequence = 0;
    chan.outgoingSequence = 1;
}

/// Send one fragment of the current message
pub fn Netchan_TransmitNextFragment(chan: &mut netchan_t) -> ComResult<()> {
    let mut send = msg_t::default();

    // write the packet header
    MSG_InitOOB(&mut send, MAX_PACKETLEN as c_int); // <-- only do the oob here

    MSG_WriteLong(&mut send, chan.outgoingSequence | FRAGMENT_BIT)?;

    // send the qport if we are a client
    if chan.sock == NS_CLIENT {
        MSG_WriteShort(&mut send, qport.get().integer())?;
    }

    // copy the reliable message to the packet first
    let mut fragment_length = FRAGMENT_SIZE;
    if chan.unsentFragmentStart + fragment_length > chan.unsentLength {
        fragment_length = chan.unsentLength - chan.unsentFragmentStart;
    }

    MSG_WriteShort(&mut send, chan.unsentFragmentStart)?;
    MSG_WriteShort(&mut send, fragment_length)?;
    let start = chan.unsentFragmentStart.max(0) as usize;
    let end = start + fragment_length.max(0) as usize;
    MSG_WriteData(&mut send, chan.unsentBuffer.get(start..end).unwrap_or(&[]))?;

    // send the datagram
    NET_SendPacket(chan.sock, send.bytes(), chan.remoteAddress);

    if showpackets.get().integer() != 0 {
        com_printf!(
            c"%s send %4i : s=%i fragment=%i,%i\n".as_ptr(),
            netsrc(chan.sock).as_ptr(),
            send.cursize,
            chan.outgoingSequence,
            chan.unsentFragmentStart,
            fragment_length,
        );
    }

    chan.unsentFragmentStart += fragment_length;

    // this exit condition is a little tricky, because a packet that is
    // exactly the fragment length still needs to send a second packet of
    // zero length so that the other side can tell there aren't more to
    // follow
    if chan.unsentFragmentStart == chan.unsentLength && fragment_length != FRAGMENT_SIZE {
        chan.outgoingSequence += 1;
        chan.unsentFragments = 0;
    }
    Ok(())
}

/// Sends a message to a connection, fragmenting if necessary. A 0 length
/// will still generate a packet.
pub fn Netchan_Transmit(chan: &mut netchan_t, data: &[u8]) -> ComResult<()> {
    let length = data.len() as c_int;
    if data.len() > MAX_MSGLEN {
        return com_err!(ERR_DROP, c"Netchan_Transmit: length = %i".as_ptr(), length);
    }
    chan.unsentFragmentStart = 0;

    // fragment large reliable messages
    if length >= FRAGMENT_SIZE {
        chan.unsentFragments = 1;
        chan.unsentLength = length;
        chan.unsentBuffer.clear();
        chan.unsentBuffer.extend_from_slice(data);

        // only send the first fragment now
        Netchan_TransmitNextFragment(chan)?;

        return Ok(());
    }

    let mut send = msg_t::default();

    // write the packet header
    MSG_InitOOB(&mut send, MAX_PACKETLEN as c_int);

    MSG_WriteLong(&mut send, chan.outgoingSequence)?;
    chan.outgoingSequence += 1;

    // send the qport if we are a client
    if chan.sock == NS_CLIENT {
        MSG_WriteShort(&mut send, qport.get().integer())?;
    }

    MSG_WriteData(&mut send, data)?;

    // send the datagram
    NET_SendPacket(chan.sock, send.bytes(), chan.remoteAddress);

    if showpackets.get().integer() != 0 {
        com_printf!(
            c"%s send %4i : s=%i ack=%i\n".as_ptr(),
            netsrc(chan.sock).as_ptr(),
            send.cursize,
            chan.outgoingSequence - 1,
            chan.incomingSequence,
        );
    }
    Ok(())
}

/// Returns qfalse if the message should not be processed due to being out
/// of order or a fragment.
///
/// Msg must be large enough to hold MAX_MSGLEN, because if this is the
/// final fragment of a multi-part message, the entire thing will be copied
/// out.
pub fn Netchan_Process(chan: &mut netchan_t, msg: &mut msg_t) -> ComResult<c_int> {
    // get sequence numbers
    MSG_BeginReadingOOB(msg);
    let mut sequence = MSG_ReadLong(msg)?;

    // check for fragment information
    let fragmented = if sequence & FRAGMENT_BIT != 0 {
        sequence &= !FRAGMENT_BIT;
        true
    } else {
        false
    };

    // read the qport if we are a server
    if chan.sock == NS_SERVER {
        MSG_ReadShort(msg)?;
    }

    // read the fragment information
    let (fragment_start, fragment_length) = if fragmented {
        let start = MSG_ReadShort(msg)?;
        (start, MSG_ReadShort(msg)?)
    } else {
        (0, 0)
    };

    let show = showpackets.get().integer() != 0;
    let showd = showdrop.get().integer() != 0 || show;
    if show {
        if fragmented {
            com_printf!(
                c"%s recv %4i : s=%i fragment=%i,%i\n".as_ptr(),
                netsrc(chan.sock).as_ptr(),
                msg.cursize,
                sequence,
                fragment_start,
                fragment_length,
            );
        } else {
            com_printf!(c"%s recv %4i : s=%i\n".as_ptr(), netsrc(chan.sock).as_ptr(), msg.cursize, sequence);
        }
    }

    //
    // discard out of order or duplicated packets
    //
    if sequence <= chan.incomingSequence {
        if showd {
            com_printf!(
                c"%s:Out of order packet %i at %i\n".as_ptr(),
                NET_AdrToString(chan.remoteAddress).as_ptr(),
                sequence,
                chan.incomingSequence,
            );
        }
        return Ok(0);
    }

    //
    // dropped packets don't keep the message from being used
    //
    chan.dropped = sequence.wrapping_sub(chan.incomingSequence.wrapping_add(1));
    if chan.dropped > 0 && showd {
        com_printf!(
            c"%s:Dropped %i packets at %i\n".as_ptr(),
            NET_AdrToString(chan.remoteAddress).as_ptr(),
            chan.dropped,
            sequence,
        );
    }

    //
    // if this is the final framgent of a reliable message, bump
    // incoming_reliable_sequence
    //
    if fragmented {
        // make sure we add the fragments in correct order: either a packet
        // was dropped, or we received this one too soon. we don't
        // reconstruct the fragments. we will wait till this fragment gets
        // to us again
        if sequence != chan.fragmentSequence {
            chan.fragmentSequence = sequence;
            chan.fragmentLength = 0;
        }

        // if we missed a fragment, dump the message
        if fragment_start != chan.fragmentLength {
            if showd {
                com_printf!(c"%s:Dropped a message fragment\n".as_ptr(), NET_AdrToString(chan.remoteAddress).as_ptr());
            }
            // we can still keep the part that we have so far, so we don't
            // need to clear chan->fragmentLength
            return Ok(0);
        }

        // copy the fragment to the fragment buffer
        let from = msg.readcount.max(0) as usize;
        let frag = msg.data.get(from..from + fragment_length.max(0) as usize);
        if fragment_length < 0
            || msg.readcount + fragment_length > msg.cursize
            || (chan.fragmentLength + fragment_length) as u32 as usize > MAX_MSGLEN
        {
            if showd {
                com_printf!(c"%s:illegal fragment length\n".as_ptr(), NET_AdrToString(chan.remoteAddress).as_ptr());
            }
            return Ok(0);
        }

        chan.fragmentBuffer.resize(chan.fragmentLength as usize, 0);
        chan.fragmentBuffer.extend_from_slice(frag.unwrap_or(&[]));

        chan.fragmentLength += fragment_length;

        // if this wasn't the last fragment, don't process anything
        if fragment_length == FRAGMENT_SIZE {
            return Ok(0);
        }

        if chan.fragmentLength > msg.maxsize {
            com_printf!(
                c"%s:fragmentLength %i > msg->maxsize\n".as_ptr(),
                NET_AdrToString(chan.remoteAddress).as_ptr(),
                chan.fragmentLength,
            );
            return Ok(0);
        }

        // copy the full message over the partial fragment

        // make sure the sequence number is still there
        if let Some(d) = msg.data.get_mut(..4) {
            d.copy_from_slice(&sequence.to_le_bytes());
        }

        // the C copies fragmentLength bytes after the 4: msg->maxsize must
        // allow for them, which the callers' MAX_MSGLEN buffers do only up
        // to MAX_MSGLEN - 4
        let n = (chan.fragmentLength as usize).min((msg.maxsize as usize).saturating_sub(4));
        let n = n.min(msg.data.len().saturating_sub(4)).min(chan.fragmentBuffer.len());
        msg.data[4..4 + n].copy_from_slice(&chan.fragmentBuffer[..n]);
        msg.cursize = chan.fragmentLength + 4;
        chan.fragmentLength = 0;
        msg.readcount = 4; // past the sequence number
        msg.bit = 32; // past the sequence number

        // clients were not acking fragmented messages
        chan.incomingSequence = sequence;

        return Ok(1);
    }

    //
    // the message can now be read from the current message pointer
    //
    chan.incomingSequence = sequence;

    Ok(1)
}

//==============================================================================

/// Compares without the port
pub fn NET_CompareBaseAdr(a: netadr_t, b: netadr_t) -> c_int {
    if a.type_ != b.type_ {
        return 0;
    }
    if a.type_ == NA_LOOPBACK {
        return 1;
    }
    if a.type_ == NA_IP {
        return (a.ip == b.ip) as c_int;
    }
    com_printf(c"NET_CompareBaseAdr: bad address type\n");
    0
}

/// The network layer's state: the packets on their way to each socket
/// (NS_CLIENT, NS_SERVER).
pub struct NetState {
    loopbacks: [VecDeque<LoopMsg>; 2],
}

static NET: Global<NetState> = Global::new(NetState { loopbacks: [VecDeque::new(), VecDeque::new()] });

/// One loopback packet: its bytes (at most MAX_PACKETLEN of them) and the
/// length it was sent with.
struct LoopMsg {
    data: Vec<u8>,
    datalen: c_int,
}

pub fn NET_AdrToString(a: netadr_t) -> CString {
    let s = if a.type_ == NA_LOOPBACK {
        "loopback".to_string()
    } else if a.type_ == NA_BOT {
        "bot".to_string()
    } else if a.type_ == NA_IP {
        format!("{}.{}.{}.{}:{}", a.ip[0], a.ip[1], a.ip[2], a.ip[3], big_short(a.port as i16) as u16)
    } else {
        let x = a.ipx;
        format!(
            "{:02x}{:02x}{:02x}{:02x}.{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}:{}",
            x[0],
            x[1],
            x[2],
            x[3],
            x[4],
            x[5],
            x[6],
            x[7],
            x[8],
            x[9],
            big_short(a.port as i16) as u16
        )
    };
    CString::new(s).unwrap_or_default()
}

pub fn NET_CompareAdr(a: netadr_t, b: netadr_t) -> c_int {
    if a.type_ != b.type_ {
        return 0;
    }
    if a.type_ == NA_LOOPBACK {
        return 1;
    }
    if a.type_ == NA_IP {
        return (a.ip == b.ip && a.port == b.port) as c_int;
    }
    com_printf(c"NET_CompareAdr: bad address type\n");
    0
}

pub fn NET_IsLocalAddress(adr: netadr_t) -> c_int {
    (adr.type_ == NA_LOOPBACK) as c_int
}

/*
=============================================================================

LOOPBACK BUFFERS FOR LOCAL PLAYER

=============================================================================
*/

/// there needs to be enough loopback messages to hold a complete gamestate
/// of maximum size
const MAX_LOOPBACK: usize = 16;

/// The next packet sent to `sock` over loopback, copied into `net_message`
/// (at most its maxsize bytes), and where it came from.
pub fn NET_GetLoopPacket(sock: u32, net_message: &mut msg_t) -> Option<netadr_t> {
    let m = NET.enter().loopbacks[sock as usize & 1].pop_front()?;

    let n = m.data.len().min(net_message.maxsize.max(0) as usize).min(net_message.data.len());
    net_message.data[..n].copy_from_slice(&m.data[..n]);
    net_message.cursize = m.datalen;
    Some(netadr_t { type_: NA_LOOPBACK, ..Default::default() })
}

pub fn NET_SendLoopPacket(sock: u32, data: &[u8], _to: netadr_t) {
    let mut net = NET.enter();
    let loop_ = &mut net.loopbacks[(sock ^ 1) as usize & 1];

    // a loopback message holds MAX_PACKETLEN
    let n = data.len().min(MAX_PACKETLEN);
    loop_.push_back(LoopMsg { data: data[..n].to_vec(), datalen: data.len() as c_int });
    if loop_.len() > MAX_LOOPBACK {
        loop_.pop_front();
    }
}

//=============================================================================

pub fn NET_SendPacket(sock: u32, data: &[u8], to: netadr_t) {
    // sequenced packets are shown in netchan, so just show oob
    if showpackets.get().integer() != 0 && data.get(..4) == Some(&[0xff; 4]) {
        com_printf!(c"send packet %4i\n".as_ptr(), data.len() as c_int);
    }

    if to.type_ == NA_LOOPBACK {
        NET_SendLoopPacket(sock, data, to);
        return;
    }
    if to.type_ == NA_BOT {
        return;
    }
    if to.type_ == NA_BAD {
        return;
    }

    crate::host::platform().send_packet(data, to);
}

/// Sends a text message in an out-of-band datagram
/// (net_out_of_band_print!)
pub fn net_out_of_band_print_fmt(sock: u32, adr: netadr_t, f: q3shared::Fmt) {
    let mut string = vec![0u8; MAX_MSGLEN];

    // set the header
    string[..4].fill(0xff);

    let mut text = vec![0 as std::ffi::c_char; MAX_MSGLEN - 4];
    f(&mut text);
    string[4..].copy_from_slice(q3core::cstr_raw::bytes(&text));

    // send the datagram
    let len = string.iter().position(|&b| b == 0).unwrap_or(string.len());
    NET_SendPacket(sock, &string[..len], adr);
}

/// Sends a data message in an out-of-band datagram (only used for
/// "connect")
pub fn NET_OutOfBandData(sock: u32, adr: netadr_t, data: &[u8]) {
    let mut string = vec![0u8; MAX_MSGLEN * 2];

    // set the header
    string[..4].fill(0xff);

    // the C copies len bytes into its 2*MAX_MSGLEN buffer unchecked
    let len = data.len().min(MAX_MSGLEN * 2 - 4);
    string[4..4 + len].copy_from_slice(&data[..len]);

    let mut mbuf = msg_t { maxsize: string.len() as c_int, data: string, ..Default::default() };
    mbuf.cursize = len as c_int + 4;
    Huff_Compress(&mut mbuf, 12);
    // send the datagram
    NET_SendPacket(sock, mbuf.bytes(), adr);
}

/// Traps "localhost" for loopback, passes everything else to system
pub fn NET_StringToAdr(s: &CStr) -> Option<netadr_t> {
    if s == c"localhost" {
        return Some(netadr_t { type_: NA_LOOPBACK, ..Default::default() });
    }

    // look for a port number
    let bytes = s.to_bytes();
    let bytes = &bytes[..bytes.len().min(MAX_STRING_CHARS - 1)];
    let (base, port) = match bytes.iter().position(|&b| b == b':') {
        Some(i) => (&bytes[..i], Some(&bytes[i + 1..])),
        None => (bytes, None),
    };
    let base = CString::new(base).unwrap_or_default();

    // a failed lookup is NA_BAD
    let mut a = crate::host::platform().string_to_adr(&base)?;

    // inet_addr returns this if out of range
    if a.ip == [255, 255, 255, 255] {
        return None;
    }

    a.port = match port {
        Some(p) => big_short(c_atoi(&CString::new(p).unwrap_or_default()) as i16) as u16,
        None => big_short(PORT_SERVER as i16) as u16,
    };

    Some(a)
}
