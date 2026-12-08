//! net_chan.c: the network channel (sequencing, fragmentation, out-of-band
//! messages), address comparison and the loopback buffers.
//!
//! Ported line for line. Differences from the C, at bounds it overruns:
//! - NET_OutOfBandPrint formats with vsnprintf into its MAX_MSGLEN buffer
//!   (the C uses vsprintf).
//! - NET_OutOfBandData refuses a length that does not fit its
//!   2*MAX_MSGLEN buffer (the C copies past it), and NET_SendLoopPacket a
//!   length over MAX_PACKETLEN (the C copies past the loopback message).
//! - NET_GetLoopPacket copies at most net_message->maxsize bytes.
//! - Netchan_Process copies a reassembled message to msg->data + 4 after
//!   checking it against msg->maxsize alone, so up to 4 bytes past the
//!   buffer; the copy here stops at msg->maxsize - 4 bytes.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{addr_of_mut, null_mut};

use q3shared::libc::*;
use q3shared::q_shared::{com_sprintf, va_, Q_strncpyz, ShortSwap};
use q3shared::{c, VaList};

use crate::common::{Com_Error, Com_Printf, ERR_DROP};
use crate::cvar::Cvar_Get;
use crate::huffman::Huff_Compress;
use crate::msg::*;
use crate::sys::{cvar_t, msg_t, netadr_t, netchan_t};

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
pub const NA_IPX: u32 = 5;
pub const NA_BROADCAST_IPX: u32 = 6;

pub const NS_CLIENT: u32 = 0;
pub const NS_SERVER: u32 = 1;

extern "C" {
    fn Sys_SendPacket(length: c_int, data: *const c_void, to: netadr_t);
    fn Sys_StringToAdr(s: *const c_char, a: *mut netadr_t) -> c_int;
}

#[no_mangle]
pub static mut showpackets: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut showdrop: *mut cvar_t = null_mut();
#[no_mangle]
pub static mut qport: *mut cvar_t = null_mut();

static netsrcString: [&[u8]; 2] = [b"client\0", b"server\0"];

#[inline]
fn netsrc(sock: u32) -> *const c_char {
    netsrcString[sock as usize & 1].as_ptr() as *const c_char
}

#[inline]
fn big_short(s: i16) -> i16 {
    ShortSwap(s)
}

#[no_mangle]
pub unsafe extern "C" fn Netchan_Init(mut port: c_int) {
    port &= 0xffff;
    showpackets = Cvar_Get(c!("showpackets"), c!("0"), CVAR_TEMP);
    showdrop = Cvar_Get(c!("showdrop"), c!("0"), CVAR_TEMP);
    qport = Cvar_Get(c!("net_qport"), va_(c!("%i"), port), CVAR_INIT);
}

/// called to open a channel to a remote system
#[no_mangle]
pub unsafe extern "C" fn Netchan_Setup(sock: u32, chan: *mut netchan_t, adr: netadr_t, qport_: c_int) {
    memset(chan as *mut c_void, 0, std::mem::size_of::<netchan_t>());

    let chan = &mut *chan;
    chan.sock = sock;
    chan.remoteAddress = adr;
    chan.qport = qport_;
    chan.incomingSequence = 0;
    chan.outgoingSequence = 1;
}

/// Send one fragment of the current message
#[no_mangle]
pub unsafe extern "C" fn Netchan_TransmitNextFragment(chan: *mut netchan_t) {
    let mut send: msg_t = std::mem::zeroed();
    let mut send_buf = [0u8; MAX_PACKETLEN];
    let chan = &mut *chan;

    // write the packet header
    MSG_InitOOB(&mut send, send_buf.as_mut_ptr(), MAX_PACKETLEN as c_int); // <-- only do the oob here

    MSG_WriteLong(&mut send, chan.outgoingSequence | FRAGMENT_BIT);

    // send the qport if we are a client
    if chan.sock == NS_CLIENT {
        MSG_WriteShort(&mut send, (*qport).integer);
    }

    // copy the reliable message to the packet first
    let mut fragment_length = FRAGMENT_SIZE;
    if chan.unsentFragmentStart + fragment_length > chan.unsentLength {
        fragment_length = chan.unsentLength - chan.unsentFragmentStart;
    }

    MSG_WriteShort(&mut send, chan.unsentFragmentStart);
    MSG_WriteShort(&mut send, fragment_length);
    MSG_WriteData(
        &mut send,
        chan.unsentBuffer.as_ptr().offset(chan.unsentFragmentStart as isize) as *const c_void,
        fragment_length,
    );

    // send the datagram
    NET_SendPacket(chan.sock, send.cursize, send.data as *const c_void, chan.remoteAddress);

    if (*showpackets).integer != 0 {
        Com_Printf(
            c!("%s send %4i : s=%i fragment=%i,%i\n"),
            netsrc(chan.sock),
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
}

/// Sends a message to a connection, fragmenting if necessary. A 0 length
/// will still generate a packet.
#[no_mangle]
pub unsafe extern "C" fn Netchan_Transmit(chan: *mut netchan_t, length: c_int, data: *const u8) {
    let mut send: msg_t = std::mem::zeroed();
    let mut send_buf = [0u8; MAX_PACKETLEN];

    if length > MAX_MSGLEN as c_int {
        Com_Error(ERR_DROP, c!("Netchan_Transmit: length = %i"), length);
    }
    (*chan).unsentFragmentStart = 0;

    // fragment large reliable messages
    if length >= FRAGMENT_SIZE {
        (*chan).unsentFragments = 1;
        (*chan).unsentLength = length;
        memcpy((*chan).unsentBuffer.as_mut_ptr() as *mut c_void, data as *const c_void, length as usize);

        // only send the first fragment now
        Netchan_TransmitNextFragment(chan);

        return;
    }

    let chan = &mut *chan;

    // write the packet header
    MSG_InitOOB(&mut send, send_buf.as_mut_ptr(), MAX_PACKETLEN as c_int);

    MSG_WriteLong(&mut send, chan.outgoingSequence);
    chan.outgoingSequence += 1;

    // send the qport if we are a client
    if chan.sock == NS_CLIENT {
        MSG_WriteShort(&mut send, (*qport).integer);
    }

    MSG_WriteData(&mut send, data as *const c_void, length);

    // send the datagram
    NET_SendPacket(chan.sock, send.cursize, send.data as *const c_void, chan.remoteAddress);

    if (*showpackets).integer != 0 {
        Com_Printf(
            c!("%s send %4i : s=%i ack=%i\n"),
            netsrc(chan.sock),
            send.cursize,
            chan.outgoingSequence - 1,
            chan.incomingSequence,
        );
    }
}

/// Returns qfalse if the message should not be processed due to being out
/// of order or a fragment.
///
/// Msg must be large enough to hold MAX_MSGLEN, because if this is the
/// final fragment of a multi-part message, the entire thing will be copied
/// out.
#[no_mangle]
pub unsafe extern "C" fn Netchan_Process(chan: *mut netchan_t, msg: *mut msg_t) -> c_int {
    let chan = &mut *chan;

    // get sequence numbers
    MSG_BeginReadingOOB(msg);
    let mut sequence = MSG_ReadLong(msg);

    // check for fragment information
    let fragmented = if sequence & FRAGMENT_BIT != 0 {
        sequence &= !FRAGMENT_BIT;
        true
    } else {
        false
    };

    // read the qport if we are a server
    if chan.sock == NS_SERVER {
        MSG_ReadShort(msg);
    }

    // read the fragment information
    let (fragment_start, fragment_length) = if fragmented {
        let start = MSG_ReadShort(msg);
        (start, MSG_ReadShort(msg))
    } else {
        (0, 0)
    };

    if (*showpackets).integer != 0 {
        if fragmented {
            Com_Printf(
                c!("%s recv %4i : s=%i fragment=%i,%i\n"),
                netsrc(chan.sock),
                (*msg).cursize,
                sequence,
                fragment_start,
                fragment_length,
            );
        } else {
            Com_Printf(c!("%s recv %4i : s=%i\n"), netsrc(chan.sock), (*msg).cursize, sequence);
        }
    }

    //
    // discard out of order or duplicated packets
    //
    if sequence <= chan.incomingSequence {
        if (*showdrop).integer != 0 || (*showpackets).integer != 0 {
            Com_Printf(
                c!("%s:Out of order packet %i at %i\n"),
                NET_AdrToString(chan.remoteAddress),
                sequence,
                chan.incomingSequence,
            );
        }
        return 0;
    }

    //
    // dropped packets don't keep the message from being used
    //
    chan.dropped = sequence.wrapping_sub(chan.incomingSequence.wrapping_add(1));
    if chan.dropped > 0 && ((*showdrop).integer != 0 || (*showpackets).integer != 0) {
        Com_Printf(
            c!("%s:Dropped %i packets at %i\n"),
            NET_AdrToString(chan.remoteAddress),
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
            if (*showdrop).integer != 0 || (*showpackets).integer != 0 {
                Com_Printf(
                    c!("%s:Dropped a message fragment\n"),
                    NET_AdrToString(chan.remoteAddress),
                    sequence,
                );
            }
            // we can still keep the part that we have so far, so we don't
            // need to clear chan->fragmentLength
            return 0;
        }

        // copy the fragment to the fragment buffer
        if fragment_length < 0
            || (*msg).readcount + fragment_length > (*msg).cursize
            || (chan.fragmentLength + fragment_length) as u32 as usize > MAX_MSGLEN
        {
            if (*showdrop).integer != 0 || (*showpackets).integer != 0 {
                Com_Printf(c!("%s:illegal fragment length\n"), NET_AdrToString(chan.remoteAddress));
            }
            return 0;
        }

        memcpy(
            chan.fragmentBuffer.as_mut_ptr().add(chan.fragmentLength as usize) as *mut c_void,
            (*msg).data.add((*msg).readcount as usize) as *const c_void,
            fragment_length as usize,
        );

        chan.fragmentLength += fragment_length;

        // if this wasn't the last fragment, don't process anything
        if fragment_length == FRAGMENT_SIZE {
            return 0;
        }

        if chan.fragmentLength > (*msg).maxsize {
            Com_Printf(
                c!("%s:fragmentLength %i > msg->maxsize\n"),
                NET_AdrToString(chan.remoteAddress),
                chan.fragmentLength,
            );
            return 0;
        }

        // copy the full message over the partial fragment

        // make sure the sequence number is still there
        ((*msg).data as *mut c_int).write_unaligned(sequence);

        // the C copies fragmentLength bytes after the 4: msg->maxsize must
        // allow for them, which the callers' MAX_MSGLEN buffers do only up
        // to MAX_MSGLEN - 4
        let n = (chan.fragmentLength as usize).min(((*msg).maxsize as usize).saturating_sub(4));
        memcpy((*msg).data.add(4) as *mut c_void, chan.fragmentBuffer.as_ptr() as *const c_void, n);
        (*msg).cursize = chan.fragmentLength + 4;
        chan.fragmentLength = 0;
        (*msg).readcount = 4; // past the sequence number
        (*msg).bit = 32; // past the sequence number

        // clients were not acking fragmented messages
        chan.incomingSequence = sequence;

        return 1;
    }

    //
    // the message can now be read from the current message pointer
    //
    chan.incomingSequence = sequence;

    1
}

//==============================================================================

/// Compares without the port
#[no_mangle]
pub unsafe extern "C" fn NET_CompareBaseAdr(a: netadr_t, b: netadr_t) -> c_int {
    if a.type_ != b.type_ {
        return 0;
    }
    if a.type_ == NA_LOOPBACK {
        return 1;
    }
    if a.type_ == NA_IP {
        return (a.ip == b.ip) as c_int;
    }
    if a.type_ == NA_IPX {
        return (a.ipx == b.ipx) as c_int;
    }
    Com_Printf(c!("NET_CompareBaseAdr: bad address type\n"));
    0
}

static mut adr_string: [c_char; 64] = [0; 64];

#[no_mangle]
pub unsafe extern "C" fn NET_AdrToString(a: netadr_t) -> *const c_char {
    let s = addr_of_mut!(adr_string) as *mut c_char;

    if a.type_ == NA_LOOPBACK {
        com_sprintf(s, 64, c!("loopback"));
    } else if a.type_ == NA_BOT {
        com_sprintf(s, 64, c!("bot"));
    } else if a.type_ == NA_IP {
        com_sprintf(
            s,
            64,
            c!("%i.%i.%i.%i:%hu"),
            a.ip[0] as c_int,
            a.ip[1] as c_int,
            a.ip[2] as c_int,
            a.ip[3] as c_int,
            big_short(a.port as i16) as c_int,
        );
    } else {
        let x = a.ipx;
        com_sprintf(
            s,
            64,
            c!("%02x%02x%02x%02x.%02x%02x%02x%02x%02x%02x:%hu"),
            x[0] as c_int,
            x[1] as c_int,
            x[2] as c_int,
            x[3] as c_int,
            x[4] as c_int,
            x[5] as c_int,
            x[6] as c_int,
            x[7] as c_int,
            x[8] as c_int,
            x[9] as c_int,
            big_short(a.port as i16) as c_int,
        );
    }

    s
}

#[no_mangle]
pub unsafe extern "C" fn NET_CompareAdr(a: netadr_t, b: netadr_t) -> c_int {
    if a.type_ != b.type_ {
        return 0;
    }
    if a.type_ == NA_LOOPBACK {
        return 1;
    }
    if a.type_ == NA_IP {
        return (a.ip == b.ip && a.port == b.port) as c_int;
    }
    if a.type_ == NA_IPX {
        return (a.ipx == b.ipx && a.port == b.port) as c_int;
    }
    Com_Printf(c!("NET_CompareAdr: bad address type\n"));
    0
}

#[no_mangle]
pub extern "C" fn NET_IsLocalAddress(adr: netadr_t) -> c_int {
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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct loopmsg_t {
    pub data: [u8; MAX_PACKETLEN],
    pub datalen: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct loopback_t {
    pub msgs: [loopmsg_t; MAX_LOOPBACK],
    pub get: c_int,
    pub send: c_int,
}

#[no_mangle]
pub static mut loopbacks: [loopback_t; 2] = unsafe { std::mem::zeroed() };

#[no_mangle]
pub unsafe extern "C" fn NET_GetLoopPacket(sock: u32, net_from: *mut netadr_t, net_message: *mut msg_t) -> c_int {
    let loop_ = &mut (*addr_of_mut!(loopbacks))[sock as usize & 1];

    if loop_.send - loop_.get > MAX_LOOPBACK as c_int {
        loop_.get = loop_.send - MAX_LOOPBACK as c_int;
    }

    if loop_.get >= loop_.send {
        return 0;
    }

    let i = (loop_.get as usize) & (MAX_LOOPBACK - 1);
    loop_.get += 1;

    let m = &loop_.msgs[i];
    let n = (m.datalen as usize).min((*net_message).maxsize.max(0) as usize);
    memcpy((*net_message).data as *mut c_void, m.data.as_ptr() as *const c_void, n);
    (*net_message).cursize = m.datalen;
    memset(net_from as *mut c_void, 0, std::mem::size_of::<netadr_t>());
    (*net_from).type_ = NA_LOOPBACK;
    1
}

#[no_mangle]
pub unsafe extern "C" fn NET_SendLoopPacket(sock: u32, length: c_int, data: *const c_void, _to: netadr_t) {
    let loop_ = &mut (*addr_of_mut!(loopbacks))[(sock ^ 1) as usize & 1];

    let i = (loop_.send as usize) & (MAX_LOOPBACK - 1);
    loop_.send += 1;

    // the C copies length bytes whatever it is; a loopback message holds
    // MAX_PACKETLEN
    let n = (length.max(0) as usize).min(MAX_PACKETLEN);
    memcpy(loop_.msgs[i].data.as_mut_ptr() as *mut c_void, data, n);
    loop_.msgs[i].datalen = length;
}

//=============================================================================

#[no_mangle]
pub unsafe extern "C" fn NET_SendPacket(sock: u32, length: c_int, data: *const c_void, to: netadr_t) {
    // sequenced packets are shown in netchan, so just show oob
    if (*showpackets).integer != 0 && (data as *const c_int).read_unaligned() == -1 {
        Com_Printf(c!("send packet %4i\n"), length);
    }

    if to.type_ == NA_LOOPBACK {
        NET_SendLoopPacket(sock, length, data, to);
        return;
    }
    if to.type_ == NA_BOT {
        return;
    }
    if to.type_ == NA_BAD {
        return;
    }

    Sys_SendPacket(length, data, to);
}

/// Sends a text message in an out-of-band datagram
unsafe extern "C" fn net_out_of_band_print_v(sock: c_int, format: *const c_char, adr: *const netadr_t, ap: VaList) {
    let mut string = [0 as c_char; MAX_MSGLEN];

    // set the header
    string[0] = -1;
    string[1] = -1;
    string[2] = -1;
    string[3] = -1;

    vsnprintf(string.as_mut_ptr().add(4), MAX_MSGLEN - 4, format, ap);

    // send the datagram
    NET_SendPacket(sock as u32, strlen(string.as_ptr()) as c_int, string.as_ptr() as *const c_void, *adr);
}

mod entry {
    q3shared::variadic!(NET_OutOfBandPrint / 2 + mem 24 => super::net_out_of_band_print_v);
}

extern "C" {
    pub fn NET_OutOfBandPrint(sock: u32, adr: netadr_t, format: *const c_char, ...);
}

/// Sends a data message in an out-of-band datagram (only used for
/// "connect")
#[no_mangle]
pub unsafe extern "C" fn NET_OutOfBandData(sock: u32, adr: netadr_t, format: *mut u8, len: c_int) {
    let mut string = vec![0u8; MAX_MSGLEN * 2];
    let mut mbuf: msg_t = std::mem::zeroed();

    // set the header
    string[0] = 0xff;
    string[1] = 0xff;
    string[2] = 0xff;
    string[3] = 0xff;

    // the C copies len bytes into its 2*MAX_MSGLEN buffer unchecked
    let len = len.clamp(0, (MAX_MSGLEN * 2 - 4) as c_int);
    for i in 0..len as usize {
        string[i + 4] = *format.add(i);
    }

    mbuf.data = string.as_mut_ptr();
    mbuf.cursize = len + 4;
    Huff_Compress(&mut mbuf as *mut msg_t as *mut crate::msg_t::Msg, 12);
    // send the datagram
    NET_SendPacket(sock, mbuf.cursize, mbuf.data as *const c_void, adr);
}

/// Traps "localhost" for loopback, passes everything else to system
#[no_mangle]
pub unsafe extern "C" fn NET_StringToAdr(s: *const c_char, a: *mut netadr_t) -> c_int {
    let mut base = [0 as c_char; MAX_STRING_CHARS];

    if strcmp(s, c!("localhost")) == 0 {
        memset(a as *mut c_void, 0, std::mem::size_of::<netadr_t>());
        (*a).type_ = NA_LOOPBACK;
        return 1;
    }

    // look for a port number
    Q_strncpyz(base.as_mut_ptr(), s, MAX_STRING_CHARS as c_int);
    let mut port = strstr(base.as_ptr(), c!(":"));
    if !port.is_null() {
        *port = 0;
        port = port.add(1);
    }

    let r = Sys_StringToAdr(base.as_ptr(), a);

    if r == 0 {
        (*a).type_ = NA_BAD;
        return 0;
    }

    // inet_addr returns this if out of range
    if (*a).ip == [255, 255, 255, 255] {
        (*a).type_ = NA_BAD;
        return 0;
    }

    if !port.is_null() {
        (*a).port = big_short(atoi(port) as i16) as u16;
    } else {
        (*a).port = big_short(PORT_SERVER as i16) as u16;
    }

    1
}

