//! The server's state: server.h's `serverStatic_t svs` and `server_t sv`,
//! sv_main.c's `gvm`, sv_world.c's world sectors and the function statics
//! the server keeps between calls, in [`ServerState`], held by the
//! [`SV`] Global (q3shared::global).
//!
//! In place of the C's arrays and pointers:
//! - `svs.clients` is a `Vec<Client>` of sv_maxclients slots; a client is
//!   named by its slot number. Each [`Client`] is the C's client_t and its
//!   netchan queue (the messages waiting behind unsent fragments), a
//!   `VecDeque` (the client_t's `netchan_start_queue`/`netchan_end_queue`
//!   stay NULL).
//! - `svs.snapshotEntities` is a `Vec` (its length the C's
//!   `numSnapshotEntities`), made afresh, zeroed, for each map.
//! - `sv.configstrings` are `CString`s, `sv.svEntities` a `Vec` of
//!   [`SvEntity`], and the world sectors a `Vec` of [`WorldSector`]: the
//!   sector tree and the entity chains in each sector are indices.
//! - `sv.state` is [`SvState`].
//!
//! What stays a pointer: the game's entities and player states
//! (`sv.gentities`, `sv.gameClients`, `client_t.gentity`: the module's
//! memory), `sv.entityParsePoint` (into the collision map's entity
//! string) and the game VM.
//!
//! Re-entrancy (see q3shared::global): a call into the game VM, the
//! botlib or the command system can come back into the server. The
//! functions that make such calls, or call something that does (dropping a
//! client calls the game; adding a reliable command can drop the client),
//! take the state with [`state`] in pieces between those calls; the rest
//! take `&mut ServerState` (or a part of it) from their caller.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::collections::VecDeque;
use std::ffi::{c_char, c_int, CStr, CString};
use std::ops::{Deref, DerefMut};
use std::ptr::null_mut;

use q3shared::global::Global;
use q3types::*;

/// The server's state.
pub struct ServerState {
    /// persistant server info
    pub svs: ServerStatic,
    /// local server
    pub sv: Server,
    /// game virtual machine
    pub gvm: *mut qcommon::vm::Vm,
    /// sv_world.c's sv_worldSectors (the tree SV_ClearWorld builds)
    pub world: Vec<WorldSector>,
    /// SV_MasterHeartbeat's `static netadr_t adr[MAX_MASTER_SERVERS]`
    pub master_adr: [netadr_t; MAX_MASTER_SERVERS as usize],
    /// SVC_RemoteCommand's `static unsigned int lasttime`
    pub rcon_lasttime: u32,
    /// SV_AddOperatorCommands' `static qboolean initialized`
    pub operator_commands: bool,
}

pub static SV: Global<ServerState> = Global::new(ServerState {
    svs: ServerStatic::new(),
    sv: Server::new(),
    gvm: null_mut(),
    world: Vec::new(),
    master_adr: unsafe { std::mem::zeroed() },
    rcon_lasttime: 0,
    operator_commands: false,
});

/// The server's state, from an entry point or between calls that can come
/// back into the server (see the module doc).
///
/// # Safety
/// As for `Global::get`: no other borrow of the state is used after this.
#[inline(always)]
pub unsafe fn state() -> &'static mut ServerState {
    SV.get()
}

/// server.h's serverStatic_t: what persists across maps.
pub struct ServerStatic {
    /// sv_init has completed
    pub initialized: bool,
    /// will be strictly increasing across level changes
    pub time: c_int,
    /// ^= SNAPFLAG_SERVERCOUNT every SV_SpawnServer()
    pub snapFlagServerBit: c_int,
    /// [sv_maxclients->integer]
    pub clients: Vec<Client>,
    /// next snapshotEntities to use
    pub nextSnapshotEntities: c_int,
    /// [numSnapshotEntities]
    pub snapshotEntities: Vec<entityState_t>,
    pub nextHeartbeatTime: c_int,
    /// to prevent invalid IPs from connecting
    pub challenges: [challenge_t; MAX_CHALLENGES as usize],
    pub authorizeAddress: netadr_t,
}

impl ServerStatic {
    pub const fn new() -> Self {
        ServerStatic {
            initialized: false,
            time: 0,
            snapFlagServerBit: 0,
            clients: Vec::new(),
            nextSnapshotEntities: 0,
            snapshotEntities: Vec::new(),
            nextHeartbeatTime: 0,
            challenges: unsafe { std::mem::zeroed() },
            authorizeAddress: unsafe { std::mem::zeroed() },
        }
    }

    /// The C's numSnapshotEntities.
    #[inline]
    pub fn numSnapshotEntities(&self) -> c_int {
        self.snapshotEntities.len() as c_int
    }

    /// The snapshot entity a running count lands on (`% numSnapshotEntities`).
    #[inline]
    pub fn snapshot_entity(&self, n: c_int) -> &entityState_t {
        &self.snapshotEntities[(n % self.numSnapshotEntities()) as usize]
    }
}

/// A client slot: the C's client_t and its netchan queue.
#[derive(Default)]
pub struct Client {
    pub cl: client_t,
    /// the messages SV_Netchan_Transmit queued behind unsent fragments,
    /// unencoded, oldest first
    pub netchan_queue: VecDeque<QueuedMsg>,
    /// SV_DirectConnect set the queue up (the C's `netchan_end_queue` not
    /// NULL): a bot's never is, and SV_Netchan_TransmitNextFragment says so
    pub netchan_queue_ready: bool,
}

impl Deref for Client {
    type Target = client_t;
    #[inline]
    fn deref(&self) -> &client_t {
        &self.cl
    }
}

impl DerefMut for Client {
    #[inline]
    fn deref_mut(&mut self) -> &mut client_t {
        &mut self.cl
    }
}

/// A queued message: MSG_Copy's copy, `msg.data` pointing into `buf`.
pub struct QueuedMsg {
    pub msg: msg_t,
    pub buf: Vec<u8>,
}

/// server.h's serverState_t.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SvState {
    /// no map loaded
    #[default]
    Dead = SS_DEAD,
    /// spawning level entities
    Loading = SS_LOADING,
    /// actively running
    Game = SS_GAME,
}

/// server.h's server_t: the level.
pub struct Server {
    pub state: SvState,
    pub restarting: bool,
    pub serverId: c_int,
    pub restartedServerId: c_int,
    pub checksumFeed: c_int,
    pub checksumFeedServerId: c_int,
    pub snapshotCounter: c_int,
    pub timeResidual: c_int,
    /// MAX_CONFIGSTRINGS of them while a map is up, none after
    /// SV_ClearServer (the C's NULLs)
    pub configstrings: Vec<CString>,
    /// MAX_GENTITIES of them
    pub svEntities: Vec<SvEntity>,
    /// used during game VM init
    pub entityParsePoint: *mut c_char,
    // the game virtual machine will update these on init and changes
    pub gentities: *mut sharedEntity_t,
    pub gentitySize: c_int,
    pub num_entities: c_int,
    pub gameClients: *mut playerState_t,
    pub gameClientSize: c_int,
    pub restartTime: c_int,
}

impl Server {
    pub const fn new() -> Self {
        Server {
            state: SvState::Dead,
            restarting: false,
            serverId: 0,
            restartedServerId: 0,
            checksumFeed: 0,
            checksumFeedServerId: 0,
            snapshotCounter: 0,
            timeResidual: 0,
            configstrings: Vec::new(),
            svEntities: Vec::new(),
            entityParsePoint: null_mut(),
            gentities: null_mut(),
            gentitySize: 0,
            num_entities: 0,
            gameClients: null_mut(),
            gameClientSize: 0,
            restartTime: 0,
        }
    }

    /// A wiped level: the C's memset of sv (svEntities zeroed).
    pub fn cleared() -> Self {
        Server { svEntities: vec![SvEntity::default(); MAX_GENTITIES as usize], ..Server::new() }
    }

    /// Configstring `index`, "" where the C's is NULL.
    pub fn configstring(&self, index: usize) -> &CStr {
        self.configstrings.get(index).map_or(c"", |s| s.as_c_str())
    }
}

/// server.h's svEntity_t, the links into the world sectors as indices.
#[derive(Clone, Copy)]
pub struct SvEntity {
    /// the sector it is linked into (an index into `ServerState::world`)
    pub worldSector: Option<usize>,
    /// the next entity in that sector's chain (an svEntities index)
    pub nextEntityInWorldSector: Option<usize>,
    /// for delta compression of initial sighting
    pub baseline: entityState_t,
    pub numClusters: c_int,
    pub clusternums: [c_int; MAX_ENT_CLUSTERS as usize],
    pub lastCluster: c_int,
    pub areanum: c_int,
    pub areanum2: c_int,
    /// used to prevent double adding from portal views
    pub snapshotCounter: c_int,
}

impl Default for SvEntity {
    fn default() -> Self {
        SvEntity {
            worldSector: None,
            nextEntityInWorldSector: None,
            baseline: unsafe { std::mem::zeroed() },
            numClusters: 0,
            clusternums: [0; MAX_ENT_CLUSTERS as usize],
            lastCluster: 0,
            areanum: 0,
            areanum2: 0,
            snapshotCounter: 0,
        }
    }
}

/// sv_world.c's worldSector_t.
#[derive(Clone, Copy, Default)]
pub struct WorldSector {
    /// -1 = leaf node
    pub axis: c_int,
    pub dist: f32,
    /// the two halves (indices into the sectors; unused in a leaf)
    pub children: [usize; 2],
    /// the first entity of the chain (an svEntities index)
    pub entities: Option<usize>,
}
