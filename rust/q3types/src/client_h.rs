//! the types and constants of `client/(client|keys|snd_public|snd_local).h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const MAX_KEYS: i32 = 256;
pub const COMMAND_HISTORY: i32 = 32;
pub const RETRANSMIT_TIMEOUT: i32 = 3000;
pub const MAX_PARSE_ENTITIES: i32 = 2048;
pub const PAINTBUFFER_SIZE: i32 = 4096;
pub const SND_CHUNK_SIZE: i32 = 1024;
pub const SND_CHUNK_SIZE_FLOAT: i32 = 512;
pub const SND_CHUNK_SIZE_BYTE: i32 = 2048;
pub const START_SAMPLE_IMMEDIATE: i32 = 2147483647;
pub const WAV_FORMAT_PCM: i32 = 1;
pub const MAX_CHANNELS: i32 = 96;
pub const MAX_RAW_SAMPLES: i32 = 16384;
pub const SENTINEL_MULAW_ZERO_RUN: i32 = 127;
pub const SENTINEL_MULAW_FOUR_BIT_RUN: i32 = 126;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct qkey_t {
    pub down: qboolean,
    pub repeats: ::core::ffi::c_int,
    pub binding: *mut ::core::ffi::c_char,
}
impl Default for qkey_t {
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
pub struct clSnapshot_t {
    pub valid: qboolean,
    pub snapFlags: ::core::ffi::c_int,
    pub serverTime: ::core::ffi::c_int,
    pub messageNum: ::core::ffi::c_int,
    pub deltaNum: ::core::ffi::c_int,
    pub ping: ::core::ffi::c_int,
    pub areamask: [byte; 32usize],
    pub cmdNum: ::core::ffi::c_int,
    pub ps: playerState_t,
    pub numEntities: ::core::ffi::c_int,
    pub parseEntitiesNum: ::core::ffi::c_int,
    pub serverCommandNum: ::core::ffi::c_int,
}
impl Default for clSnapshot_t {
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
pub struct outPacket_t {
    pub p_cmdNumber: ::core::ffi::c_int,
    pub p_serverTime: ::core::ffi::c_int,
    pub p_realtime: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct clientActive_t {
    pub timeoutcount: ::core::ffi::c_int,
    pub snap: clSnapshot_t,
    pub serverTime: ::core::ffi::c_int,
    pub oldServerTime: ::core::ffi::c_int,
    pub oldFrameServerTime: ::core::ffi::c_int,
    pub serverTimeDelta: ::core::ffi::c_int,
    pub extrapolatedSnapshot: qboolean,
    pub newSnapshots: qboolean,
    pub gameState: gameState_t,
    pub mapname: [::core::ffi::c_char; 64usize],
    pub parseEntitiesNum: ::core::ffi::c_int,
    pub mouseDx: [::core::ffi::c_int; 2usize],
    pub mouseDy: [::core::ffi::c_int; 2usize],
    pub mouseIndex: ::core::ffi::c_int,
    pub joystickAxis: [::core::ffi::c_int; 6usize],
    pub cgameUserCmdValue: ::core::ffi::c_int,
    pub cgameSensitivity: f32,
    pub cmds: [usercmd_t; 64usize],
    pub cmdNumber: ::core::ffi::c_int,
    pub outPackets: [outPacket_t; 32usize],
    pub viewangles: vec3_t,
    pub serverId: ::core::ffi::c_int,
    pub snapshots: [clSnapshot_t; 32usize],
    pub entityBaselines: [entityState_t; 1024usize],
    pub parseEntities: [entityState_t; 2048usize],
}
impl Default for clientActive_t {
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
pub struct clientConnection_t {
    pub clientNum: ::core::ffi::c_int,
    pub lastPacketSentTime: ::core::ffi::c_int,
    pub lastPacketTime: ::core::ffi::c_int,
    pub serverAddress: netadr_t,
    pub connectTime: ::core::ffi::c_int,
    pub connectPacketCount: ::core::ffi::c_int,
    pub serverMessage: [::core::ffi::c_char; 1024usize],
    pub challenge: ::core::ffi::c_int,
    pub checksumFeed: ::core::ffi::c_int,
    pub reliableSequence: ::core::ffi::c_int,
    pub reliableAcknowledge: ::core::ffi::c_int,
    pub reliableCommands: [[::core::ffi::c_char; 1024usize]; 64usize],
    pub serverMessageSequence: ::core::ffi::c_int,
    pub serverCommandSequence: ::core::ffi::c_int,
    pub lastExecutedServerCommand: ::core::ffi::c_int,
    pub serverCommands: [[::core::ffi::c_char; 1024usize]; 64usize],
    pub download: fileHandle_t,
    pub downloadTempName: [::core::ffi::c_char; 4096usize],
    pub downloadName: [::core::ffi::c_char; 4096usize],
    pub downloadNumber: ::core::ffi::c_int,
    pub downloadBlock: ::core::ffi::c_int,
    pub downloadCount: ::core::ffi::c_int,
    pub downloadSize: ::core::ffi::c_int,
    pub downloadList: [::core::ffi::c_char; 1024usize],
    pub downloadRestart: qboolean,
    pub demoName: [::core::ffi::c_char; 64usize],
    pub spDemoRecording: qboolean,
    pub demorecording: qboolean,
    pub demoplaying: qboolean,
    pub demowaiting: qboolean,
    pub firstDemoFrameSkipped: qboolean,
    pub demofile: fileHandle_t,
    pub timeDemoFrames: ::core::ffi::c_int,
    pub timeDemoStart: ::core::ffi::c_int,
    pub timeDemoBaseTime: ::core::ffi::c_int,
    pub netchan: netchan_t,
}
impl Default for clientConnection_t {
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
pub struct ping_t {
    pub adr: netadr_t,
    pub start: ::core::ffi::c_int,
    pub time: ::core::ffi::c_int,
    pub info: [::core::ffi::c_char; 1024usize],
}
impl Default for ping_t {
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
pub struct serverInfo_t {
    pub adr: netadr_t,
    pub hostName: [::core::ffi::c_char; 32usize],
    pub mapName: [::core::ffi::c_char; 32usize],
    pub game: [::core::ffi::c_char; 32usize],
    pub netType: ::core::ffi::c_int,
    pub gameType: ::core::ffi::c_int,
    pub clients: ::core::ffi::c_int,
    pub maxClients: ::core::ffi::c_int,
    pub minPing: ::core::ffi::c_int,
    pub maxPing: ::core::ffi::c_int,
    pub ping: ::core::ffi::c_int,
    pub visible: qboolean,
    pub punkbuster: ::core::ffi::c_int,
}
impl Default for serverInfo_t {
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
pub struct serverAddress_t {
    pub ip: [byte; 4usize],
    pub port: ::core::ffi::c_ushort,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct clientStatic_t {
    pub state: connstate_t,
    pub keyCatchers: ::core::ffi::c_int,
    pub cddialog: qboolean,
    pub servername: [::core::ffi::c_char; 4096usize],
    pub rendererStarted: qboolean,
    pub soundStarted: qboolean,
    pub soundRegistered: qboolean,
    pub uiStarted: qboolean,
    pub cgameStarted: qboolean,
    pub framecount: ::core::ffi::c_int,
    pub frametime: ::core::ffi::c_int,
    pub realtime: ::core::ffi::c_int,
    pub realFrametime: ::core::ffi::c_int,
    pub numlocalservers: ::core::ffi::c_int,
    pub localServers: [serverInfo_t; 128usize],
    pub numglobalservers: ::core::ffi::c_int,
    pub globalServers: [serverInfo_t; 4096usize],
    pub numGlobalServerAddresses: ::core::ffi::c_int,
    pub globalServerAddresses: [serverAddress_t; 4096usize],
    pub numfavoriteservers: ::core::ffi::c_int,
    pub favoriteServers: [serverInfo_t; 128usize],
    pub nummplayerservers: ::core::ffi::c_int,
    pub mplayerServers: [serverInfo_t; 128usize],
    pub pingUpdateSource: ::core::ffi::c_int,
    pub masterNum: ::core::ffi::c_int,
    pub updateServer: netadr_t,
    pub updateChallenge: [::core::ffi::c_char; 1024usize],
    pub updateInfoString: [::core::ffi::c_char; 1024usize],
    pub authorizeServer: netadr_t,
    pub glconfig: glconfig_t,
    pub charSetShader: qhandle_t,
    pub whiteShader: qhandle_t,
    pub consoleShader: qhandle_t,
}
impl Default for clientStatic_t {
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
pub struct kbutton_t {
    pub down: [::core::ffi::c_int; 2usize],
    pub downtime: ::core::ffi::c_uint,
    pub msec: ::core::ffi::c_uint,
    pub active: qboolean,
    pub wasPressed: qboolean,
}
impl Default for kbutton_t {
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
pub struct portable_samplepair_t {
    pub left: ::core::ffi::c_int,
    pub right: ::core::ffi::c_int,
}
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct adpcm_state {
    pub sample: ::core::ffi::c_short,
    pub index: ::core::ffi::c_char,
}
pub type adpcm_state_t = adpcm_state;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct sndBuffer_s {
    pub sndChunk: [::core::ffi::c_short; 1024usize],
    pub next: *mut sndBuffer_s,
    pub size: ::core::ffi::c_int,
    pub adpcm: adpcm_state_t,
}
impl Default for sndBuffer_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type sndBuffer = sndBuffer_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct sfx_s {
    pub soundData: *mut sndBuffer,
    pub defaultSound: qboolean,
    pub inMemory: qboolean,
    pub soundCompressed: qboolean,
    pub soundCompressionMethod: ::core::ffi::c_int,
    pub soundLength: ::core::ffi::c_int,
    pub soundName: [::core::ffi::c_char; 64usize],
    pub lastTimeUsed: ::core::ffi::c_int,
    pub next: *mut sfx_s,
}
impl Default for sfx_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type sfx_t = sfx_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct dma_t {
    pub channels: ::core::ffi::c_int,
    pub samples: ::core::ffi::c_int,
    pub submission_chunk: ::core::ffi::c_int,
    pub samplebits: ::core::ffi::c_int,
    pub speed: ::core::ffi::c_int,
    pub buffer: *mut byte,
}
impl Default for dma_t {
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
pub struct loopSound_s {
    pub origin: vec3_t,
    pub velocity: vec3_t,
    pub sfx: *mut sfx_t,
    pub mergeFrame: ::core::ffi::c_int,
    pub active: qboolean,
    pub kill: qboolean,
    pub doppler: qboolean,
    pub dopplerScale: f32,
    pub oldDopplerScale: f32,
    pub framenum: ::core::ffi::c_int,
}
impl Default for loopSound_s {
    fn default() -> Self {
        let mut s = ::core::mem::MaybeUninit::<Self>::uninit();
        unsafe {
            ::core::ptr::write_bytes(s.as_mut_ptr(), 0, 1);
            s.assume_init()
        }
    }
}
pub type loopSound_t = loopSound_s;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct channel_t {
    pub allocTime: ::core::ffi::c_int,
    pub startSample: ::core::ffi::c_int,
    pub entnum: ::core::ffi::c_int,
    pub entchannel: ::core::ffi::c_int,
    pub leftvol: ::core::ffi::c_int,
    pub rightvol: ::core::ffi::c_int,
    pub master_vol: ::core::ffi::c_int,
    pub dopplerScale: f32,
    pub oldDopplerScale: f32,
    pub origin: vec3_t,
    pub fixed_origin: qboolean,
    pub thesfx: *mut sfx_t,
    pub doppler: qboolean,
}
impl Default for channel_t {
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
pub struct wavinfo_t {
    pub format: ::core::ffi::c_int,
    pub rate: ::core::ffi::c_int,
    pub width: ::core::ffi::c_int,
    pub channels: ::core::ffi::c_int,
    pub samples: ::core::ffi::c_int,
    pub dataofs: ::core::ffi::c_int,
}
