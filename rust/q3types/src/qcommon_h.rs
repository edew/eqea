//! the types and constants of `qcommon/(qcommon|cm_public).h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const PACKET_BACKUP: i32 = 32;
pub const PACKET_MASK: i32 = 31;
pub const MAX_PACKET_USERCMDS: i32 = 32;
pub const PORT_ANY: i32 = -1;
pub const MAX_RELIABLE_COMMANDS: i32 = 64;
pub const MAX_MSGLEN: i32 = 16384;
pub const MAX_DOWNLOAD_WINDOW: i32 = 8;
pub const MAX_DOWNLOAD_BLKSIZE: i32 = 2048;
pub const PROTOCOL_VERSION: i32 = 68;
pub const UPDATE_SERVER_NAME: &[u8; 23] = b"update.quake3arena.com\0";
pub const MASTER_SERVER_NAME: &[u8; 23] = b"master.quake3arena.com\0";
pub const AUTHORIZE_SERVER_NAME: &[u8; 26] = b"authorize.quake3arena.com\0";
pub const PORT_MASTER: i32 = 27950;
pub const PORT_UPDATE: i32 = 27951;
pub const PORT_AUTHORIZE: i32 = 27952;
pub const PORT_SERVER: i32 = 27960;
pub const NUM_SERVER_PORTS: i32 = 4;
pub const FS_GENERAL_REF: i32 = 1;
pub const FS_UI_REF: i32 = 2;
pub const FS_CGAME_REF: i32 = 4;
pub const FS_QAGAME_REF: i32 = 8;
pub const NUM_ID_PAKS: i32 = 9;
pub const MAX_FILE_HANDLES: i32 = 64;
pub const BASEGAME: &[u8; 7] = b"baseq3\0";
pub const MAX_EDIT_LINE: i32 = 256;
pub const CPUID_GENERIC: i32 = 0;
pub const MAXPRINTMSG: i32 = 4096;
pub const HMAX: i32 = 256;
pub const SV_ENCODE_START: i32 = 4;
pub const SV_DECODE_START: i32 = 12;
pub const CL_ENCODE_START: i32 = 12;
pub const CL_DECODE_START: i32 = 4;
/// A message: its bytes (`data`, `maxsize` of them) and the read/write
/// cursors. In-band messages are a Huffman bitstream, out-of-band ones
/// plain bytes (msg.c).
#[derive(Debug, Clone, Default)]
pub struct msg_t {
    pub allowoverflow: qboolean,
    pub overflowed: qboolean,
    pub oob: qboolean,
    /// `maxsize` bytes
    pub data: Vec<u8>,
    pub maxsize: ::core::ffi::c_int,
    pub cursize: ::core::ffi::c_int,
    pub readcount: ::core::ffi::c_int,
    pub bit: ::core::ffi::c_int,
}

impl msg_t {
    /// An empty message with room for `maxsize` bytes (MSG_Init).
    pub fn with_capacity(maxsize: ::core::ffi::c_int) -> msg_t {
        let maxsize = maxsize.max(0);
        msg_t { data: vec![0; maxsize as usize], maxsize, ..Default::default() }
    }

    /// A message holding `bytes` (a received packet), with room for
    /// `maxsize` bytes at least.
    pub fn from_bytes(bytes: &[u8], maxsize: ::core::ffi::c_int) -> msg_t {
        let maxsize = maxsize.max(bytes.len() as ::core::ffi::c_int);
        let mut m = msg_t::with_capacity(maxsize);
        m.data[..bytes.len()].copy_from_slice(bytes);
        m.cursize = bytes.len() as ::core::ffi::c_int;
        m
    }

    /// The `cursize` bytes written so far.
    pub fn bytes(&self) -> &[u8] {
        &self.data[..(self.cursize.max(0) as usize).min(self.data.len())]
    }
}

pub use q3zero::Words;
q3zero::words!(entityState_t, playerState_t);
pub const NA_BOT: netadrtype_t = 0;
pub const NA_BAD: netadrtype_t = 1;
pub const NA_LOOPBACK: netadrtype_t = 2;
pub const NA_BROADCAST: netadrtype_t = 3;
pub const NA_IP: netadrtype_t = 4;
pub const NA_IPX: netadrtype_t = 5;
pub const NA_BROADCAST_IPX: netadrtype_t = 6;
pub type netadrtype_t = ::core::ffi::c_uint;
pub const NS_CLIENT: netsrc_t = 0;
pub const NS_SERVER: netsrc_t = 1;
pub type netsrc_t = ::core::ffi::c_uint;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct netadr_t {
    pub type_: netadrtype_t,
    pub ip: [byte; 4usize],
    pub ipx: [byte; 10usize],
    pub port: ::core::ffi::c_ushort,
}
crate::zeroed_default!(netadr_t);
impl netadr_t {
    /// The size of [`netadr_t::to_bytes`]: the C struct's, which has no padding
    pub const WIRE_SIZE: usize = 20;

    /// The address as the C struct lies in memory (native-endian type and port)
    pub fn to_bytes(&self) -> [u8; Self::WIRE_SIZE] {
        let mut b = [0u8; Self::WIRE_SIZE];
        b[0..4].copy_from_slice(&self.type_.to_ne_bytes());
        b[4..8].copy_from_slice(&self.ip);
        b[8..18].copy_from_slice(&self.ipx);
        b[18..20].copy_from_slice(&self.port.to_ne_bytes());
        b
    }

    /// [`netadr_t::to_bytes`]'s inverse, of the first `WIRE_SIZE` bytes
    pub fn from_bytes(b: &[u8]) -> netadr_t {
        let mut a = netadr_t::default();
        a.type_ = netadrtype_t::from_ne_bytes([b[0], b[1], b[2], b[3]]);
        a.ip.copy_from_slice(&b[4..8]);
        a.ipx.copy_from_slice(&b[8..18]);
        a.port = u16::from_ne_bytes([b[18], b[19]]);
        a
    }
}
#[derive(Debug, Clone, Default)]
pub struct netchan_t {
    pub sock: netsrc_t,
    pub dropped: ::core::ffi::c_int,
    pub remoteAddress: netadr_t,
    pub qport: ::core::ffi::c_int,
    pub incomingSequence: ::core::ffi::c_int,
    pub outgoingSequence: ::core::ffi::c_int,
    pub fragmentSequence: ::core::ffi::c_int,
    pub fragmentLength: ::core::ffi::c_int,
    /// the fragments received so far (`fragmentLength` bytes)
    pub fragmentBuffer: Vec<u8>,
    pub unsentFragments: qboolean,
    pub unsentFragmentStart: ::core::ffi::c_int,
    pub unsentLength: ::core::ffi::c_int,
    /// the message being sent in fragments (`unsentLength` bytes)
    pub unsentBuffer: Vec<u8>,
}
pub const svc_bad: svc_ops_e = 0;
pub const svc_nop: svc_ops_e = 1;
pub const svc_gamestate: svc_ops_e = 2;
pub const svc_configstring: svc_ops_e = 3;
pub const svc_baseline: svc_ops_e = 4;
pub const svc_serverCommand: svc_ops_e = 5;
pub const svc_download: svc_ops_e = 6;
pub const svc_snapshot: svc_ops_e = 7;
pub const svc_EOF: svc_ops_e = 8;
pub type svc_ops_e = ::core::ffi::c_uint;
pub const clc_bad: clc_ops_e = 0;
pub const clc_nop: clc_ops_e = 1;
pub const clc_move: clc_ops_e = 2;
pub const clc_moveNoDelta: clc_ops_e = 3;
pub const clc_clientCommand: clc_ops_e = 4;
pub const clc_EOF: clc_ops_e = 5;
pub type clc_ops_e = ::core::ffi::c_uint;
pub const VMI_NATIVE: vmInterpret_t = 0;
pub const VMI_BYTECODE: vmInterpret_t = 1;
pub const VMI_COMPILED: vmInterpret_t = 2;
pub type vmInterpret_t = ::core::ffi::c_uint;
pub const TRAP_MEMSET: sharedTraps_t = 100;
pub const TRAP_MEMCPY: sharedTraps_t = 101;
pub const TRAP_STRNCPY: sharedTraps_t = 102;
pub const TRAP_SIN: sharedTraps_t = 103;
pub const TRAP_COS: sharedTraps_t = 104;
pub const TRAP_ATAN2: sharedTraps_t = 105;
pub const TRAP_SQRT: sharedTraps_t = 106;
pub const TRAP_MATRIXMULTIPLY: sharedTraps_t = 107;
pub const TRAP_ANGLEVECTORS: sharedTraps_t = 108;
pub const TRAP_PERPENDICULARVECTOR: sharedTraps_t = 109;
pub const TRAP_FLOOR: sharedTraps_t = 110;
pub const TRAP_CEIL: sharedTraps_t = 111;
pub const TRAP_TESTPRINTINT: sharedTraps_t = 112;
pub const TRAP_TESTPRINTFLOAT: sharedTraps_t = 113;
pub type sharedTraps_t = ::core::ffi::c_uint;
pub type xcommand_t = ::core::option::Option<unsafe fn()>;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct field_t {
    pub cursor: ::core::ffi::c_int,
    pub scroll: ::core::ffi::c_int,
    pub widthInChars: ::core::ffi::c_int,
    pub buffer: [::core::ffi::c_char; 256usize],
}
crate::zeroed_default!(field_t);
pub const TAG_FREE: memtag_t = 0;
pub const TAG_GENERAL: memtag_t = 1;
pub const TAG_BOTLIB: memtag_t = 2;
pub const TAG_RENDERER: memtag_t = 3;
pub const TAG_SMALL: memtag_t = 4;
pub const TAG_STATIC: memtag_t = 5;
pub type memtag_t = ::core::ffi::c_uint;
pub const AXIS_SIDE: joystickAxis_t = 0;
pub const AXIS_FORWARD: joystickAxis_t = 1;
pub const AXIS_UP: joystickAxis_t = 2;
pub const AXIS_ROLL: joystickAxis_t = 3;
pub const AXIS_YAW: joystickAxis_t = 4;
pub const AXIS_PITCH: joystickAxis_t = 5;
pub const MAX_JOYSTICK_AXIS: joystickAxis_t = 6;
pub type joystickAxis_t = ::core::ffi::c_uint;
pub const SE_NONE: sysEventType_t = 0;
pub const SE_KEY: sysEventType_t = 1;
pub const SE_CHAR: sysEventType_t = 2;
pub const SE_MOUSE: sysEventType_t = 3;
pub const SE_JOYSTICK_AXIS: sysEventType_t = 4;
pub const SE_CONSOLE: sysEventType_t = 5;
pub const SE_PACKET: sysEventType_t = 6;
pub type sysEventType_t = ::core::ffi::c_uint;
/// A system event: `evPtr` owns the console line (with its NUL) or, for
/// SE_PACKET, the sender's [`netadr_t::to_bytes`] followed by the packet
#[derive(Debug, Clone, Default)]
pub struct sysEvent_t {
    pub evTime: ::core::ffi::c_int,
    pub evType: sysEventType_t,
    pub evValue: ::core::ffi::c_int,
    pub evValue2: ::core::ffi::c_int,
    pub evPtrLength: ::core::ffi::c_int,
    pub evPtr: Vec<u8>,
}
