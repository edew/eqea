//! the types and constants of `server/server.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const PERS_SCORE: i32 = 0;
pub const MAX_ENT_CLUSTERS: i32 = 16;
pub const MAX_CHALLENGES: i32 = 1024;
pub const AUTHORIZE_TIMEOUT: i32 = 5000;
pub const MAX_MASTERS: i32 = 8;
pub const MAX_MASTER_SERVERS: i32 = 5;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct svEntity_s {
    pub worldSector: *mut worldSector_s,
    pub nextEntityInWorldSector: *mut svEntity_s,
    pub baseline: entityState_t,
    pub numClusters: ::core::ffi::c_int,
    pub clusternums: [::core::ffi::c_int; 16usize],
    pub lastCluster: ::core::ffi::c_int,
    pub areanum: ::core::ffi::c_int,
    pub areanum2: ::core::ffi::c_int,
    pub snapshotCounter: ::core::ffi::c_int,
}
impl Default for svEntity_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type svEntity_t = svEntity_s;
pub const SS_DEAD: serverState_t = 0;
pub const SS_LOADING: serverState_t = 1;
pub const SS_GAME: serverState_t = 2;
pub type serverState_t = ::core::ffi::c_uint;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct server_t {
    pub state: serverState_t,
    pub restarting: qboolean,
    pub serverId: ::core::ffi::c_int,
    pub restartedServerId: ::core::ffi::c_int,
    pub checksumFeed: ::core::ffi::c_int,
    pub checksumFeedServerId: ::core::ffi::c_int,
    pub snapshotCounter: ::core::ffi::c_int,
    pub timeResidual: ::core::ffi::c_int,
    pub nextFrameTime: ::core::ffi::c_int,
    pub models: [*mut cmodel_s; 256usize],
    pub configstrings: [*mut ::core::ffi::c_char; 1024usize],
    pub svEntities: [svEntity_t; 1024usize],
    pub entityParsePoint: *mut ::core::ffi::c_char,
    pub gentities: *mut sharedEntity_t,
    pub gentitySize: ::core::ffi::c_int,
    pub num_entities: ::core::ffi::c_int,
    pub gameClients: *mut playerState_t,
    pub gameClientSize: ::core::ffi::c_int,
    pub restartTime: ::core::ffi::c_int,
}
impl Default for server_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct clientSnapshot_t {
    pub areabytes: ::core::ffi::c_int,
    pub areabits: [byte; 32usize],
    pub ps: playerState_t,
    pub num_entities: ::core::ffi::c_int,
    pub first_entity: ::core::ffi::c_int,
    pub messageSent: ::core::ffi::c_int,
    pub messageAcked: ::core::ffi::c_int,
    pub messageSize: ::core::ffi::c_int,
}
pub const CS_FREE: clientState_t = 0;
pub const CS_ZOMBIE: clientState_t = 1;
pub const CS_CONNECTED: clientState_t = 2;
pub const CS_PRIMED: clientState_t = 3;
pub const CS_ACTIVE: clientState_t = 4;
pub type clientState_t = ::core::ffi::c_uint;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct netchan_buffer_s {
    pub msg: msg_t,
    pub msgBuffer: [byte; 16384usize],
    pub next: *mut netchan_buffer_s,
}
impl Default for netchan_buffer_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type netchan_buffer_t = netchan_buffer_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct client_s {
    pub state: clientState_t,
    pub userinfo: [::core::ffi::c_char; 1024usize],
    pub reliableCommands: [[::core::ffi::c_char; 1024usize]; 64usize],
    pub reliableSequence: ::core::ffi::c_int,
    pub reliableAcknowledge: ::core::ffi::c_int,
    pub reliableSent: ::core::ffi::c_int,
    pub messageAcknowledge: ::core::ffi::c_int,
    pub gamestateMessageNum: ::core::ffi::c_int,
    pub challenge: ::core::ffi::c_int,
    pub lastUsercmd: usercmd_t,
    pub lastMessageNum: ::core::ffi::c_int,
    pub lastClientCommand: ::core::ffi::c_int,
    pub lastClientCommandString: [::core::ffi::c_char; 1024usize],
    pub gentity: *mut sharedEntity_t,
    pub name: [::core::ffi::c_char; 32usize],
    pub downloadName: [::core::ffi::c_char; 64usize],
    pub download: fileHandle_t,
    pub downloadSize: ::core::ffi::c_int,
    pub downloadCount: ::core::ffi::c_int,
    pub downloadClientBlock: ::core::ffi::c_int,
    pub downloadCurrentBlock: ::core::ffi::c_int,
    pub downloadXmitBlock: ::core::ffi::c_int,
    pub downloadBlocks: [*mut ::core::ffi::c_uchar; 8usize],
    pub downloadBlockSize: [::core::ffi::c_int; 8usize],
    pub downloadEOF: qboolean,
    pub downloadSendTime: ::core::ffi::c_int,
    pub deltaMessage: ::core::ffi::c_int,
    pub nextReliableTime: ::core::ffi::c_int,
    pub lastPacketTime: ::core::ffi::c_int,
    pub lastConnectTime: ::core::ffi::c_int,
    pub nextSnapshotTime: ::core::ffi::c_int,
    pub rateDelayed: qboolean,
    pub timeoutCount: ::core::ffi::c_int,
    pub frames: [clientSnapshot_t; 32usize],
    pub ping: ::core::ffi::c_int,
    pub rate: ::core::ffi::c_int,
    pub snapshotMsec: ::core::ffi::c_int,
    pub pureAuthentic: ::core::ffi::c_int,
    pub gotCP: qboolean,
    pub netchan: netchan_t,
    pub netchan_start_queue: *mut netchan_buffer_t,
    pub netchan_end_queue: *mut *mut netchan_buffer_t,
}
impl Default for client_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type client_t = client_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct challenge_t {
    pub adr: netadr_t,
    pub challenge: ::core::ffi::c_int,
    pub time: ::core::ffi::c_int,
    pub pingTime: ::core::ffi::c_int,
    pub firstTime: ::core::ffi::c_int,
    pub connected: qboolean,
}
impl Default for challenge_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct serverStatic_t {
    pub initialized: qboolean,
    pub time: ::core::ffi::c_int,
    pub snapFlagServerBit: ::core::ffi::c_int,
    pub clients: *mut client_t,
    pub numSnapshotEntities: ::core::ffi::c_int,
    pub nextSnapshotEntities: ::core::ffi::c_int,
    pub snapshotEntities: *mut entityState_t,
    pub nextHeartbeatTime: ::core::ffi::c_int,
    pub challenges: [challenge_t; 1024usize],
    pub redirectAddress: netadr_t,
    pub authorizeAddress: netadr_t,
}
impl Default for serverStatic_t {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct worldSector_s {
    pub _address: u8,
}
