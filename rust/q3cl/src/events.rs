//! The event loop (common.c's Com_EventLoop and Com_RunAndTimeServerPacket):
//! the platform's events go to the client's input, the console's lines to
//! the command buffer, and the packets to the client or the server. A
//! dedicated engine has no client: its input and client packets are dropped.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3shared::error::ComResult;
use q3shared::{com_err, com_printf};
use std::ffi::{c_int, CString};

use q3types::{msg_t, netadr_t};
use qcommon::cmd::Cbuf_AddText;
use qcommon::common::{com_speeds, com_sv_running, Com_GetEvent, Com_PacketDropped, ERR_FATAL};
use qcommon::host::{is_dedicated, platform};
use qcommon::net_chan::{NET_GetLoopPacket, NS_CLIENT, NS_SERVER};

use crate::host;

const SE_NONE: c_int = 0;
const SE_KEY: c_int = 1;
const SE_CHAR: c_int = 2;
const SE_MOUSE: c_int = 3;
const SE_JOYSTICK_AXIS: c_int = 4;
const SE_CONSOLE: c_int = 5;
const SE_PACKET: c_int = 6;

const MAX_MSGLEN: c_int = 16384;

/// `v` up to its first NUL, as a CString (a C string read from bytes)
fn cstring_of(mut v: Vec<u8>) -> CString {
    if let Some(n) = v.iter().position(|&b| b == 0) {
        v.truncate(n);
    }
    CString::new(v).unwrap_or_default()
}

pub fn Com_RunAndTimeServerPacket(ev_from: &netadr_t, buf: &mut msg_t) -> ComResult<()> {
    let mut t1 = 0;

    if com_speeds.get().integer() != 0 {
        t1 = platform().milliseconds();
    }

    q3sv::host::packet_event(*ev_from, buf)?;

    if com_speeds.get().integer() != 0 {
        let t2 = platform().milliseconds();
        let msec = t2 - t1;
        if com_speeds.get().integer() == 3 {
            com_printf!(c"SV_PacketEvent time: %i\n", msec);
        }
    }
    Ok(())
}

/// Returns last event time
pub fn Com_EventLoop() -> ComResult<c_int> {
    let mut buf = msg_t::with_capacity(MAX_MSGLEN);
    let client = !is_dedicated();

    loop {
        let ev = Com_GetEvent();

        // if no more events are available
        if ev.evType as c_int == SE_NONE {
            // manually send packet events for the loopback channel
            while let Some(ev_from) = NET_GetLoopPacket(NS_CLIENT, &mut buf) {
                if client {
                    host::packet_event(ev_from, &mut buf)?;
                }
            }

            while let Some(ev_from) = NET_GetLoopPacket(NS_SERVER, &mut buf) {
                // if the server just shut down, flush the events
                if com_sv_running.get().integer() != 0 {
                    Com_RunAndTimeServerPacket(&ev_from, &mut buf)?;
                }
            }

            return Ok(ev.evTime);
        }

        match ev.evType as c_int {
            SE_NONE => {}
            SE_KEY => {
                if client {
                    host::key_event(ev.evValue, ev.evValue2 != 0, ev.evTime as u32)?
                }
            }
            SE_CHAR => {
                if client {
                    host::char_event(ev.evValue)?
                }
            }
            SE_MOUSE => {
                if client {
                    host::mouse_event(ev.evValue, ev.evValue2, ev.evTime)?
                }
            }
            SE_JOYSTICK_AXIS => {
                if client {
                    host::joystick_event(ev.evValue, ev.evValue2, ev.evTime)?
                }
            }
            SE_CONSOLE => {
                Cbuf_AddText(&cstring_of(ev.evPtr));
                Cbuf_AddText(c"\n");
            }
            SE_PACKET => {
                // this cvar allows simulation of connections that drop a
                // lot of packets. Note that loopback connections don't go
                // through here at all.
                if !Com_PacketDropped() {
                    // the sender's address, then the packet
                    let size = ev.evPtr.len() as c_int - netadr_t::WIRE_SIZE as c_int;

                    // we must copy the contents of the message out, because
                    // the event buffers are only large enough to hold the
                    // exact payload, but channel messages need to be large
                    // enough to hold fragment reassembly
                    if size as u32 > buf.maxsize as u32 {
                        com_printf!(c"Com_EventLoop: oversize packet\n");
                        continue;
                    }
                    let ev_from = netadr_t::from_bytes(&ev.evPtr);
                    buf.cursize = size;
                    buf.data[..size as usize].copy_from_slice(&ev.evPtr[netadr_t::WIRE_SIZE..]);
                    if com_sv_running.get().integer() != 0 {
                        Com_RunAndTimeServerPacket(&ev_from, &mut buf)?;
                    } else if client {
                        host::packet_event(ev_from, &mut buf)?;
                    }
                }
            }
            t => return com_err!(ERR_FATAL, c"Com_EventLoop: bad event type %i", t),
        }
    }
}
