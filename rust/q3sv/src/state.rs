//! The server's state: server.h's `serverStatic_t svs` and `server_t sv`,
//! sv_main.c's `gvm`, sv_world.c's world sectors and the function statics
//! the server keeps between calls, in [`ServerState`], held by the
//! [`SV`] Global (q3shared::global).
//!
//! # Access convention (settled here; the other files follow it)
//!
//! There is no accessor that hands out a mutable borrow of ServerState for the program's lifetime. The
//! state is entered once at an entry point, with [`enter`] (a panicking
//! guard, [`Entry`]), and passed down as the first parameter,
//! `sv: &mut ServerState` (or a part of it, `&mut sv.svs`, when that is all
//! a function needs). A function below an entry point never calls `enter`.
//!
//! The entry points are: the host trait's methods (host.rs), the command
//! handlers (`fn() -> ComResult<()>`, sv_ccmds.rs), the game's syscalls
//! (the `GameImports` methods, game_imports.rs; the QVM's syscall handler,
//! sv_game.rs) and the botlib's imports (sv_bot.rs).
//!
//! # Re-entrancy
//!
//! A call out of the server can come back into it, and the guard must not
//! be held across such a call, or the nested `enter` panics. These calls
//! are:
//! - `vm_call` into the game (every `GAME_*` call: init, run frame, client
//!   connect/begin/command/disconnect, console command ...), whose module
//!   then calls the server through its imports (`trap_*`): a native game
//!   or a QVM's syscall handler enters the state again;
//! - `Cmd_ExecuteString` (a rcon command runs the server's own command
//!   handlers; `Cbuf_ExecuteText` with `EXEC_NOW` likewise).
//!
//! Such a call is made as `park(sv, || vm_call(...))` (or the wrappers in
//! sv_game.rs built on it): `sv` is moved into a slot for the duration of
//! the call, the nested `enter` takes it from there, and it is moved back
//! when the call returns (the same idea as q3game's `park`). The callee's
//! trap_DropClient (-> `GAME_CLIENT_DISCONNECT` -> `vm_call` again) and
//! trap_BotUserCommand (-> `SV_ClientThink` ...) are the nested entries
//! that themselves park for their own calls into the game.
//!
//! Anything the closure of a `park` needs from `sv` is read before it.
//! After the call, `sv` is the state the nested entries left behind: read
//! it afresh (a snapshot of a client's slot taken before the call is stale).
//!
//! Calls into the client (`CL_*`), the cvar and file systems do not come
//! back into the server and are made with `sv` held.
//!
//! # What the state owns
//!
//! In place of the C's arrays and pointers:
//! - `svs.clients` is a `Vec<Client>` of sv_maxclients slots; a client is
//!   named by its slot number. Each [`Client`] is the C's client_t with its
//!   download blocks owned (`Option<Vec<u8>>`), its entity an entity number
//!   (`Option<usize>`) and its netchan queue (the messages waiting behind
//!   unsent fragments), a `VecDeque`.
//! - `svs.snapshotEntities` is a `Vec` (its length the C's
//!   `numSnapshotEntities`), made afresh, zeroed, for each map.
//! - `sv.configstrings` are `Option<CString>`s, `sv.svEntities` a `Vec` of
//!   [`SvEntity`], and the world sectors a `Vec` of [`WorldSector`]: the
//!   sector tree and the entity chains in each sector are indices.
//! - `sv.state` is [`SvState`]; the game VM is a `VmHandle`.
//! - the collision map's entity string and the game's cursor into it
//!   (`sv.entityParsePoint`) are `entityString` and an offset into it.
//!
//! What is not the server's: the game's entities and player states
//! (`sv.gentities`, `sv.gameClients`). The game module owns that memory
//! (the native game's `Vec`s, or a QVM's data segment) and tells the server
//! where it is with trap_LocateGameData; [`gamemem::GameMem`] is the one
//! primitive that reads it, bounds-checked (see its doc).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::collections::VecDeque;
use std::ffi::{c_char, c_int, CStr, CString};
use std::ops::{Deref, DerefMut};

use q3shared::global::Entered;
use q3types::*;
use qcommon::vm::VmHandle;

pub use gamemem::GameMem;

/// The server's state.
pub struct ServerState {
    /// persistant server info
    pub svs: ServerStatic,
    /// local server
    pub sv: Server,
    /// game virtual machine (None: the C's NULL `gvm`)
    pub gvm: Option<VmHandle>,
    /// sv_world.c's sv_worldSectors (the tree SV_ClearWorld builds)
    pub world: Vec<WorldSector>,
    /// SV_MasterHeartbeat's `static netadr_t adr[MAX_MASTER_SERVERS]`
    pub master_adr: [netadr_t; MAX_MASTER_SERVERS as usize],
    /// SVC_RemoteCommand's `static unsigned int lasttime`
    pub rcon_lasttime: u32,
    /// SV_AddOperatorCommands' `static qboolean initialized`
    pub operator_commands: bool,
}

impl ServerState {
    pub fn new() -> ServerState {
        ServerState {
            svs: ServerStatic::new(),
            sv: Server::new(),
            gvm: None,
            world: Vec::new(),
            master_adr: [q3zero::zeroed(); MAX_MASTER_SERVERS as usize],
            rcon_lasttime: 0,
            operator_commands: false,
        }
    }

    /// A copy of the game's entity `n` (the C's SV_GentityNum, `sv.gentities`
    /// at the game's stride); the zero entity out of bounds.
    #[inline]
    pub fn gentity(&self, n: c_int) -> sharedEntity_t {
        usize::try_from(n).map_or_else(|_| sharedEntity_t::default(), |n| self.sv.gentities.get(n))
    }

    /// Writes the game's entity `n` back.
    #[inline]
    pub fn set_gentity(&self, n: c_int, e: &sharedEntity_t) {
        if let Ok(n) = usize::try_from(n) {
            self.sv.gentities.set(n, e);
        }
    }

    /// Changes the game's entity `n` in place.
    #[inline]
    pub fn edit_gentity<R>(&self, n: c_int, f: impl FnOnce(&mut sharedEntity_t) -> R) -> Option<R> {
        self.sv.gentities.edit(usize::try_from(n).ok()?, f)
    }

    /// A copy of the game's playerState_t of client `n` (the C's SV_GameClientNum).
    #[inline]
    pub fn game_client(&self, n: c_int) -> playerState_t {
        usize::try_from(n).map_or_else(|_| playerState_t::default(), |n| self.sv.gameClients.get(n))
    }

    #[inline]
    pub fn set_game_client(&self, n: c_int, p: &playerState_t) {
        if let Ok(n) = usize::try_from(n) {
            self.sv.gameClients.set(n, p);
        }
    }

    #[inline]
    pub fn edit_game_client<R>(&self, n: c_int, f: impl FnOnce(&mut playerState_t) -> R) -> Option<R> {
        self.sv.gameClients.edit(usize::try_from(n).ok()?, f)
    }
}

impl Default for ServerState {
    fn default() -> Self {
        ServerState::new()
    }
}

q3shared::global!(pub static SV: ServerState = ServerState {
    svs: ServerStatic::new(),
    sv: Server::new(),
    gvm: None,
    world: Vec::new(),
    master_adr: [q3zero::zeroed(); MAX_MASTER_SERVERS as usize],
    rcon_lasttime: 0,
    operator_commands: false,
};);

// The state an outer call parked for a nested entry
q3shared::global!(static PARKED: Option<Box<ServerState>> = None;);

/// What an entry point holds: the state itself, or, when the server's call
/// into the game (or the command system) comes back into the server while
/// the outer call holds it, the state the outer call parked ([`park`]).
pub enum Entry {
    Owned(Entered<'static, ServerState>),
    Parked(Option<Box<ServerState>>),
}

impl Deref for Entry {
    type Target = ServerState;
    fn deref(&self) -> &ServerState {
        match self {
            Entry::Owned(s) => s,
            Entry::Parked(b) => b.as_ref().unwrap(),
        }
    }
}

impl DerefMut for Entry {
    fn deref_mut(&mut self) -> &mut ServerState {
        match self {
            Entry::Owned(s) => s,
            Entry::Parked(b) => b.as_mut().unwrap(),
        }
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        if let Entry::Parked(b) = self {
            *PARKED.enter() = b.take();
        }
    }
}

/// The state at an entry point: exclusive for as long as the guard lives.
/// A nested entry (from a call made inside [`park`]) gets the state the
/// outer call parked; any other second entry panics.
#[track_caller]
pub fn enter() -> Entry {
    match SV.try_enter() {
        Some(s) => Entry::Owned(s),
        None => Entry::Parked(Some(
            PARKED.enter().take().expect("server entered twice: re-entrant use of the server's state"),
        )),
    }
}

/// Runs `f`, a call that can come back into the server (a call into the
/// game, `Cmd_ExecuteString`), with `sv` moved out into the slot a nested
/// [`enter`] takes it from, and moved back after. Read what `f` needs
/// from `sv` before; read `sv` afresh after.
pub fn park<R>(sv: &mut ServerState, f: impl FnOnce() -> R) -> R {
    let mut parked = Box::new(ServerState::new());
    std::mem::swap(sv, &mut *parked);
    *PARKED.enter() = Some(parked);
    struct Restore<'a>(&'a mut ServerState);
    impl Drop for Restore<'_> {
        fn drop(&mut self) {
            if let Some(mut b) = PARKED.enter().take() {
                std::mem::swap(self.0, &mut *b);
            }
        }
    }
    let _restore = Restore(sv);
    f()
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
            challenges: [q3zero::zeroed(); MAX_CHALLENGES as usize],
            authorizeAddress: q3zero::zeroed(),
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

/// A client slot: server.h's client_t, and its netchan queue.
pub struct Client {
    pub state: clientState_t,
    /// name = value pairs
    pub userinfo: [c_char; MAX_INFO_STRING as usize],
    /// ring buffer of the reliable commands, each a string of
    /// MAX_STRING_CHARS
    pub reliableCommands: [[c_char; MAX_STRING_CHARS as usize]; MAX_RELIABLE_COMMANDS as usize],
    /// last added reliable message, not necessarily sent or acknowledged yet
    pub reliableSequence: c_int,
    /// last acknowledged reliable message
    pub reliableAcknowledge: c_int,
    /// last client reliable command acknowledged by the server
    pub messageAcknowledge: c_int,
    pub gamestateMessageNum: c_int,
    pub challenge: c_int,
    pub lastUsercmd: usercmd_t,
    /// reliable client message sequence
    pub lastClientCommand: c_int,
    pub lastClientCommandString: [c_char; MAX_STRING_CHARS as usize],
    /// the entity number of the client's gentity (the C's `gentity`
    /// pointer, always SV_GentityNum of the slot); None: the C's NULL
    pub gentity: Option<usize>,
    /// extracted from userinfo, high bits masked
    pub name: [c_char; MAX_NAME_LENGTH as usize],
    /// if not empty string, we are downloading
    pub downloadName: [c_char; MAX_QPATH as usize],
    /// file being downloaded
    pub download: fileHandle_t,
    /// total bytes (can't use EOF because of paks)
    pub downloadSize: c_int,
    /// bytes sent
    pub downloadCount: c_int,
    /// last block we sent to the client, awaiting ack
    pub downloadClientBlock: c_int,
    /// current block number
    pub downloadCurrentBlock: c_int,
    /// last block we xmited
    pub downloadXmitBlock: c_int,
    /// the buffers for the download blocks, `None` when not allocated
    /// (each MAX_DOWNLOAD_BLKSIZE bytes)
    pub downloadBlocks: [Option<Vec<u8>>; MAX_DOWNLOAD_WINDOW as usize],
    pub downloadBlockSize: [c_int; MAX_DOWNLOAD_WINDOW as usize],
    pub downloadEOF: qboolean,
    /// time we last got an ack from the client
    pub downloadSendTime: c_int,
    /// frame last client usercmd message
    pub deltaMessage: c_int,
    /// svs.time when another reliable command will be allowed
    pub nextReliableTime: c_int,
    /// svs.time when packet was last received
    pub lastPacketTime: c_int,
    /// svs.time when connection started
    pub lastConnectTime: c_int,
    /// send another snapshot when svs.time >= nextSnapshotTime
    pub nextSnapshotTime: c_int,
    /// true if nextSnapshotTime was set based on rate instead of snapshotMsec
    pub rateDelayed: qboolean,
    /// must timeout a few frames in a row so debugging doesn't break
    pub timeoutCount: c_int,
    pub frames: [clientSnapshot_t; PACKET_BACKUP as usize],
    /// milliseconds
    pub ping: c_int,
    /// bytes / second
    pub rate: c_int,
    /// requests a snapshot every snapshotMsec unless rate choked
    pub snapshotMsec: c_int,
    pub pureAuthentic: c_int,
    /// TTimo - additional flag to indicate if a userinfo is a CP
    pub gotCP: qboolean,
    pub netchan: netchan_t,
    /// the messages SV_Netchan_Transmit queued behind unsent fragments,
    /// unencoded (each the message's `cursize` bytes), oldest first
    pub netchan_queue: VecDeque<Vec<u8>>,
    /// SV_DirectConnect set the queue up (the C's `netchan_end_queue` not
    /// NULL): a bot's never is, and SV_Netchan_TransmitNextFragment says so
    pub netchan_queue_ready: bool,
}

impl Default for Client {
    fn default() -> Self {
        Client {
            state: CS_FREE,
            userinfo: [0; MAX_INFO_STRING as usize],
            reliableCommands: [[0; MAX_STRING_CHARS as usize]; MAX_RELIABLE_COMMANDS as usize],
            reliableSequence: 0,
            reliableAcknowledge: 0,
            messageAcknowledge: 0,
            gamestateMessageNum: 0,
            challenge: 0,
            lastUsercmd: usercmd_t::default(),
            lastClientCommand: 0,
            lastClientCommandString: [0; MAX_STRING_CHARS as usize],
            gentity: None,
            name: [0; MAX_NAME_LENGTH as usize],
            downloadName: [0; MAX_QPATH as usize],
            download: 0,
            downloadSize: 0,
            downloadCount: 0,
            downloadClientBlock: 0,
            downloadCurrentBlock: 0,
            downloadXmitBlock: 0,
            downloadBlocks: std::array::from_fn(|_| None),
            downloadBlockSize: [0; MAX_DOWNLOAD_WINDOW as usize],
            downloadEOF: 0,
            downloadSendTime: 0,
            deltaMessage: 0,
            nextReliableTime: 0,
            lastPacketTime: 0,
            lastConnectTime: 0,
            nextSnapshotTime: 0,
            rateDelayed: 0,
            timeoutCount: 0,
            frames: std::array::from_fn(|_| clientSnapshot_t::default()),
            ping: 0,
            rate: 0,
            snapshotMsec: 0,
            pureAuthentic: 0,
            gotCP: 0,
            netchan: netchan_t::default(),
            netchan_queue: VecDeque::new(),
            netchan_queue_ready: false,
        }
    }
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
    /// MAX_CONFIGSTRINGS of them while a map is up (a string is `None`
    /// before SV_SpawnServer fills them, the C's NULL), none after
    /// SV_ClearServer
    pub configstrings: Vec<Option<CString>>,
    /// MAX_GENTITIES of them
    pub svEntities: Vec<SvEntity>,
    /// the collision map's entity string, for the game's
    /// trap_GetEntityToken (`entityParsePoint` points into it)
    pub entityString: std::borrow::Cow<'static, CStr>,
    /// the offset into `entityString` the game parses from; None: the C's
    /// NULL (parsing has reached the end)
    pub entityParsePoint: Option<usize>,
    // the game virtual machine will update these on init and changes
    /// the game's entities (trap_LocateGameData's gEnts, at the game's
    /// struct size)
    pub gentities: GameMem<sharedEntity_t>,
    pub num_entities: c_int,
    /// the game's player states, likewise
    pub gameClients: GameMem<playerState_t>,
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
            entityString: std::borrow::Cow::Borrowed(c""),
            entityParsePoint: None,
            gentities: GameMem::none(),
            num_entities: 0,
            gameClients: GameMem::none(),
            restartTime: 0,
        }
    }

    /// A wiped level: the C's memset of sv (svEntities zeroed).
    pub fn cleared() -> Self {
        Server { svEntities: vec![SvEntity::default(); MAX_GENTITIES as usize], ..Server::new() }
    }

    /// Configstring `index`, "" where the C's is NULL.
    pub fn configstring(&self, index: usize) -> &CStr {
        self.configstrings.get(index).and_then(|s| s.as_deref()).unwrap_or(c"")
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
            baseline: entityState_t::default(),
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

/// Memory the game module owns and the server reads and writes: what
/// trap_LocateGameData hands over. The server never holds a reference into
/// it (the game rewrites it freely between its calls): a record is copied
/// out ([`GameMem::get`]), changed, and copied back ([`GameMem::set`]).
pub mod gamemem {
    use q3shared::lent;
    use q3types::{playerState_t, sharedEntity_t, Words};
    use qcommon::vm::{vm_get, VmHandle};
    use std::marker::PhantomData;

    /// A record type the native game lends the server an array of
    pub trait Lent: Sized {
        fn count() -> usize;
        fn read(m: &dyn lent::GameMemory, i: usize) -> Option<Self>;
        fn write(m: &mut dyn lent::GameMemory, i: usize, v: &Self) -> bool;
    }

    impl Lent for sharedEntity_t {
        fn count() -> usize {
            lent::with(|m| m.map_or(0, |m| m.entity_capacity()))
        }
        fn read(m: &dyn lent::GameMemory, i: usize) -> Option<Self> {
            m.entity(i)
        }
        fn write(m: &mut dyn lent::GameMemory, i: usize, v: &Self) -> bool {
            m.set_entity(i, v)
        }
    }

    impl Lent for playerState_t {
        fn count() -> usize {
            lent::with(|m| m.map_or(0, |m| m.client_capacity()))
        }
        fn read(m: &dyn lent::GameMemory, i: usize) -> Option<Self> {
            m.client(i)
        }
        fn write(m: &mut dyn lent::GameMemory, i: usize, v: &Self) -> bool {
            m.set_client(i, v)
        }
    }

    #[derive(Clone, Copy)]
    enum Source {
        None,
        /// a native game's array, lent (q3shared::lent)
        Native,
        /// a bytecode game's data segment, at this address
        Vm(VmHandle, isize),
    }

    /// An array of `count` elements of `T` in the game module's memory,
    /// `stride` bytes apart (the game's struct is larger than the server's
    /// `T`, which it begins with).
    #[derive(Clone, Copy)]
    pub struct GameMem<T> {
        src: Source,
        count: usize,
        stride: usize,
        _t: PhantomData<T>,
    }

    impl<T: Words + Lent + Default> GameMem<T> {
        /// No memory located (the C's NULL).
        pub const fn none() -> Self {
            GameMem { src: Source::None, count: 0, stride: 0, _t: PhantomData }
        }

        /// The native game's lent array (trap_LocateGameData): as many
        /// elements as the game holds.
        pub fn native() -> Self {
            GameMem { src: Source::Native, count: T::count(), stride: 0, _t: PhantomData }
        }

        /// A bytecode game's array at `addr` of its data segment.
        pub fn vm(vm: VmHandle, addr: isize, count: usize, stride: usize) -> Self {
            GameMem { src: Source::Vm(vm, addr), count, stride, _t: PhantomData }
        }

        /// The number of elements located.
        pub fn len(&self) -> usize {
            self.count
        }

        pub fn is_empty(&self) -> bool {
            self.count == 0
        }

        /// A copy of element `i`; None out of bounds (or if the memory
        /// cannot be read). A native game that has not lent its arrays is
        /// a bug (a syscall that reaches the entities must lend them).
        pub fn try_get(&self, i: usize) -> Option<T> {
            if i >= self.count {
                return None;
            }
            match self.src {
                Source::None => None,
                Source::Native => lent::with(|m| match m {
                    Some(m) => T::read(m, i),
                    None => panic!("the game's entities are not lent to the server"),
                }),
                Source::Vm(h, addr) => {
                    let off = i.checked_mul(self.stride)?;
                    let vm = vm_get(h)?;
                    let bytes = vm.mem_read(addr.wrapping_add(off as isize), std::mem::size_of::<T>())?;
                    if bytes.len() < std::mem::size_of::<T>() {
                        return None;
                    }
                    let mut v = T::default();
                    for (d, c) in v.words_mut().iter_mut().zip(bytes.chunks_exact(4)) {
                        *d = i32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                    }
                    Some(v)
                }
            }
        }

        /// A copy of element `i`: the zero element out of bounds (where the
        /// C read whatever lay there).
        pub fn get(&self, i: usize) -> T {
            self.try_get(i).unwrap_or_default()
        }

        /// Writes element `i` back; false out of bounds.
        pub fn set(&self, i: usize, v: &T) -> bool {
            if i >= self.count {
                return false;
            }
            match self.src {
                Source::None => false,
                Source::Native => lent::with(|m| match m {
                    Some(m) => T::write(m, i, v),
                    None => panic!("the game's entities are not lent to the server"),
                }),
                Source::Vm(h, addr) => {
                    let Some(off) = i.checked_mul(self.stride) else { return false };
                    match vm_get(h) {
                        Some(vm) => {
                            let b: Vec<u8> = v.words().iter().flat_map(|w| w.to_le_bytes()).collect();
                            vm.mem_write(addr.wrapping_add(off as isize), &b)
                        }
                        None => false,
                    }
                }
            }
        }

        /// Changes element `i` in place (copy out, `f`, copy back).
        pub fn edit<R>(&self, i: usize, f: impl FnOnce(&mut T) -> R) -> Option<R> {
            let mut v = self.try_get(i)?;
            let r = f(&mut v);
            self.set(i, &v);
            Some(r)
        }
    }
}
