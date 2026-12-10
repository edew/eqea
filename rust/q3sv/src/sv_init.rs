//! sv_init.c: configstrings and userinfo, starting a server and spawning
//! a map (`SV_SpawnServer`), changing sv_maxclients, `SV_Init` (the cvars)
//! and `SV_Shutdown`.
//!
//! Where the C is unspecified or undefined:
//! - `sv.checksumFeed = ((int)rand() << 16) ^ rand()`: the order of the two
//!   rand() calls is unspecified; gcc (the build's compiler) calls the
//!   left one first, as here. The shift of a value up to 2^31-1 by 16
//!   overflows int (undefined, and outside -fwrapv); it is the two's
//!   complement wrap here, which is what gcc's code does.
//! - `systemInfo` is a 16384-byte local; `Q_strncpyz` bounds the copy.
//! - `SV_ChangeMaxClients` (a map change with a new sv_maxclients) copies
//!   each client_t into the new array as it is, and a client whose
//!   netchan queue is empty keeps `netchan_end_queue` pointing at the old
//!   array's `netchan_start_queue`, which is freed: the next message
//!   queued behind unsent fragments is written into freed zone memory
//!   (and SV_FinalMessage at shutdown can do it). Here an empty queue's
//!   end pointer is moved to the new client's `netchan_start_queue`.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int, c_void};
use std::mem::size_of;
use std::ptr::{addr_of_mut, write_bytes};

use q3shared::c;
use q3shared::cvar::CvarRef;
use q3shared::libc::{rand, srand, strcmp, strlen};
use q3shared::q_shared::{Info_ValueForKey, Q_strncpyz};
use qcommon::cm::load::{CM_ClearMap, CM_LoadMap};
use qcommon::common::{com_dedicated, com_errorEntered, com_frameTime, com_sv_running, Com_Milliseconds, CopyString, Hunk_Alloc, Hunk_AllocateTempMemory, Hunk_Clear, Hunk_FreeTempMemory, Hunk_SetMark, Z_Free, Z_Malloc};
use qcommon::cvar::{cvar_modifiedFlags, Cvar_Get, Cvar_InfoString, Cvar_InfoString_Big, Cvar_Set, Cvar_VariableValue};
use qcommon::files::{
    FS_ClearPakReferences, FS_FCloseFile, FS_FOpenFileRead, FS_LoadedPakChecksums, FS_LoadedPakNames,
    FS_ReferencedPakChecksums, FS_ReferencedPakNames, FS_Restart,
};
use qcommon::net_chan::{NA_BOT, NA_LOOPBACK};
use qcommon::vm::vm_call;

use crate::engine::{CL_Disconnect, CL_MapLoading, CL_ShutdownAll};
use crate::sv_bot::{SV_BotFrame, SV_BotInitBotLib, SV_BotInitCvars};
use crate::sv_ccmds::{SV_AddOperatorCommands, SV_Heartbeat_f, SV_RemoveOperatorCommands};
use crate::sv_client::SV_DropClient;
use crate::sv_game::{SV_GentityNum, SV_InitGameProgs, SV_ShutdownGameProgs};
use crate::sv_main::*;
use crate::sv_snapshot::SV_SendClientSnapshot;
use crate::sv_world::SV_ClearWorld;
use q3types::*;

pub(crate) unsafe fn SV_SetConfigstring(index: c_int, mut val: *const c_char) {
    let maxChunkSize: c_int = MAX_STRING_CHARS - 24;

    if index < 0 || index >= MAX_CONFIGSTRINGS {
        com_error!(ERR_DROP as c_int, c!("SV_SetConfigstring: bad index %i\n"), index);
    }

    if val.is_null() {
        val = c!("");
    }

    // don't bother broadcasting an update if no change
    if strcmp(val, sv.configstrings[index as usize]) == 0 {
        return;
    }

    // change the string in sv
    Z_Free(sv.configstrings[index as usize] as *mut c_void);
    sv.configstrings[index as usize] = CopyString(val);

    // send it to all the clients if we aren't
    // spawning a new server
    if sv.state == SS_GAME || sv.restarting != 0 {
        // send the data to all relevent clients
        let mut client = svs.clients;
        for _i in 0..sv_maxclients.get().integer() {
            let cl = client;
            client = client.add(1);
            if (*cl).state < CS_PRIMED {
                continue;
            }
            // do not always send server info to all clients
            if index == CS_SERVERINFO && !(*cl).gentity.is_null() && ((*(*cl).gentity).r.svFlags & SVF_NOSERVERINFO) != 0 {
                continue;
            }

            let len = strlen(val) as c_int;
            if len >= maxChunkSize {
                let mut sent: c_int = 0;
                let mut remaining = len;
                let mut buf = [0 as c_char; MAX_STRING_CHARS as usize];

                while remaining > 0 {
                    let cmd = if sent == 0 {
                        c!("bcs0")
                    } else if remaining < maxChunkSize {
                        c!("bcs2")
                    } else {
                        c!("bcs1")
                    };
                    Q_strncpyz(buf.as_mut_ptr(), val.offset(sent as isize), maxChunkSize);

                    SV_SendServerCommand!(cl, c!("%s %i \"%s\"\n"), cmd, index, buf.as_ptr());

                    sent += maxChunkSize - 1;
                    remaining -= maxChunkSize - 1;
                }
            } else {
                // standard cs, just send it
                SV_SendServerCommand!(cl, c!("cs %i \"%s\"\n"), index, val);
            }
        }
    }
}

pub(crate) unsafe fn SV_GetConfigstring(index: c_int, buffer: *mut c_char, bufferSize: c_int) {
    if bufferSize < 1 {
        com_error!(ERR_DROP as c_int, c!("SV_GetConfigstring: bufferSize == %i"), bufferSize);
    }
    if index < 0 || index >= MAX_CONFIGSTRINGS {
        com_error!(ERR_DROP as c_int, c!("SV_GetConfigstring: bad index %i\n"), index);
    }
    if sv.configstrings[index as usize].is_null() {
        *buffer = 0;
        return;
    }

    Q_strncpyz(buffer, sv.configstrings[index as usize], bufferSize);
}

pub(crate) unsafe fn SV_SetUserinfo(index: c_int, mut val: *const c_char) {
    if index < 0 || index >= sv_maxclients.get().integer() {
        com_error!(ERR_DROP as c_int, c!("SV_SetUserinfo: bad index %i\n"), index);
    }

    if val.is_null() {
        val = c!("");
    }

    let cl = &mut *svs.clients.offset(index as isize);
    Q_strncpyz(cl.userinfo.as_mut_ptr(), val, MAX_INFO_STRING);
    Q_strncpyz(cl.name.as_mut_ptr(), Info_ValueForKey(val, c!("name")), MAX_NAME_LENGTH);
}

pub(crate) unsafe fn SV_GetUserinfo(index: c_int, buffer: *mut c_char, bufferSize: c_int) {
    if bufferSize < 1 {
        com_error!(ERR_DROP as c_int, c!("SV_GetUserinfo: bufferSize == %i"), bufferSize);
    }
    if index < 0 || index >= sv_maxclients.get().integer() {
        com_error!(ERR_DROP as c_int, c!("SV_GetUserinfo: bad index %i\n"), index);
    }
    Q_strncpyz(buffer, (*svs.clients.offset(index as isize)).userinfo.as_ptr(), bufferSize);
}

/// Entity baselines are used to compress non-delta messages
/// to the clients -- only the fields that differ from the
/// baseline will be transmitted
pub(crate) unsafe fn SV_CreateBaseline() {
    let mut entnum = 1;
    while entnum < sv.num_entities {
        let svent = SV_GentityNum(entnum);
        if (*svent).r.linked != 0 {
            (*svent).s.number = entnum;

            //
            // take current state as baseline
            //
            sv.svEntities[entnum as usize].baseline = (*svent).s;
        }
        entnum += 1;
    }
}

pub(crate) unsafe fn SV_BoundMaxClients(minimum: c_int) {
    // get the current maxclients value
    Cvar_Get(c!("sv_maxclients"), c!("8"), 0);

    sv_maxclients.get().set_modified(false);

    if sv_maxclients.get().integer() < minimum {
        Cvar_Set(c!("sv_maxclients"), va!(c!("%i"), minimum));
    } else if sv_maxclients.get().integer() > MAX_CLIENTS {
        Cvar_Set(c!("sv_maxclients"), va!(c!("%i"), MAX_CLIENTS));
    }
}

/// The number of snapshot entities for sv_maxclients clients.
unsafe fn num_snapshot_entities() -> c_int {
    if com_dedicated.get().integer() != 0 {
        sv_maxclients.get().integer().wrapping_mul(PACKET_BACKUP * 64)
    } else {
        // we don't need nearly as many when playing locally
        sv_maxclients.get().integer().wrapping_mul(4 * 64)
    }
}

/// Called when a host starts a map when it wasn't running
/// one before.  Successive map or map_restart commands will
/// NOT cause this to be called, unless the game is exited to
/// the menu system first.
pub(crate) unsafe fn SV_Startup() {
    if svs.initialized != 0 {
        com_error!(ERR_FATAL as c_int, c!("SV_Startup: svs.initialized"));
    }
    SV_BoundMaxClients(1);

    svs.clients = Z_Malloc((size_of::<client_t>() as c_int).wrapping_mul(sv_maxclients.get().integer())) as *mut client_t;
    svs.numSnapshotEntities = num_snapshot_entities();
    svs.initialized = 1;

    Cvar_Set(c!("sv_running"), c!("1"));
}

pub(crate) unsafe fn SV_ChangeMaxClients() {
    // get the highest client number in use
    let mut count: c_int = 0;
    for i in 0..sv_maxclients.get().integer() {
        if (*svs.clients.offset(i as isize)).state >= CS_CONNECTED && i > count {
            count = i;
        }
    }
    count += 1;

    let oldMaxClients = sv_maxclients.get().integer();
    // never go below the highest client number in use
    SV_BoundMaxClients(count);
    // if still the same
    if sv_maxclients.get().integer() == oldMaxClients {
        return;
    }

    let oldClients = Hunk_AllocateTempMemory(count * size_of::<client_t>() as c_int) as *mut client_t;
    // copy the clients to hunk memory
    for i in 0..count as isize {
        if (*svs.clients.offset(i)).state >= CS_CONNECTED {
            *oldClients.offset(i) = *svs.clients.offset(i);
        } else {
            write_bytes(oldClients.offset(i), 0, 1);
        }
    }

    // free old clients arrays
    Z_Free(svs.clients as *mut c_void);

    // allocate new clients
    svs.clients = Z_Malloc(sv_maxclients.get().integer() * size_of::<client_t>() as c_int) as *mut client_t;
    write_bytes(svs.clients, 0, sv_maxclients.get().integer() as usize);

    // copy the clients over
    for i in 0..count as isize {
        if (*oldClients.offset(i)).state >= CS_CONNECTED {
            *svs.clients.offset(i) = *oldClients.offset(i);
            // the C copies netchan_end_queue as it is: with an empty queue
            // it still points at the old (freed) client's
            // netchan_start_queue (see the module doc)
            let cl = svs.clients.offset(i);
            // (a bot's is NULL: it never had a netchan)
            if !(*cl).netchan_end_queue.is_null() && (*cl).netchan_start_queue.is_null() {
                (*cl).netchan_end_queue = addr_of_mut!((*cl).netchan_start_queue);
            }
        }
    }

    // free the old clients on the hunk
    Hunk_FreeTempMemory(oldClients as *mut c_void);

    // allocate new snapshot entities
    svs.numSnapshotEntities = num_snapshot_entities();
}

pub(crate) unsafe fn SV_ClearServer() {
    for i in 0..MAX_CONFIGSTRINGS as usize {
        if !sv.configstrings[i].is_null() {
            Z_Free(sv.configstrings[i] as *mut c_void);
        }
    }
    write_bytes(addr_of_mut!(sv), 0, 1);
}

/// touch the cgame.vm so that a pure client can load it if it's in a seperate pk3
pub(crate) unsafe fn SV_TouchCGame() {
    let mut f: fileHandle_t = 0;
    let mut filename = [0 as c_char; MAX_QPATH as usize];

    com_sprintf!(filename.as_mut_ptr(), filename.len() as c_int, c!("vm/%s.qvm"), c!("cgame"));
    FS_FOpenFileRead(filename.as_ptr(), &mut f, 0);
    if f != 0 {
        FS_FCloseFile(f);
    }
}

/// SV_SpawnServer's `char systemInfo[16384]`: a local in the C; static
/// here to keep 16 KB off the stack.
static mut systemInfo: [c_char; 16384] = [0; 16384];

/// Change the server to a new map, taking all connected
/// clients along with it.
/// This is NOT called for map_restart
pub unsafe fn SV_SpawnServer(server: *mut c_char, killBots: c_int) {
    let mut checksum: c_int = 0;
    let mut isBot: c_int;

    // shut down the existing game if it is running
    SV_ShutdownGameProgs();

    com_printf!(c!("------ Server Initialization ------\n"));
    com_printf!(c!("Server: %s\n"), server);

    // if not running a dedicated server CL_MapLoading will connect the client to the server
    // also print some status stuff
    CL_MapLoading();

    // make sure all the client stuff is unloaded
    CL_ShutdownAll();

    // clear the whole hunk because we're (re)loading the server
    Hunk_Clear();

    // clear collision map data
    CM_ClearMap();

    // init client structures and svs.numSnapshotEntities
    if Cvar_VariableValue(c!("sv_running")) == 0.0 {
        SV_Startup();
    } else {
        // check for maxclients change
        if sv_maxclients.get().modified() {
            SV_ChangeMaxClients();
        }
    }

    // clear pak references
    FS_ClearPakReferences(0);

    // allocate the snapshot entities on the hunk
    svs.snapshotEntities =
        Hunk_Alloc((size_of::<entityState_t>() as c_int).wrapping_mul(svs.numSnapshotEntities), h_high)
            as *mut entityState_t;
    svs.nextSnapshotEntities = 0;

    // toggle the server bit so clients can detect that a
    // server has changed
    svs.snapFlagServerBit ^= SNAPFLAG_SERVERCOUNT;

    // set nextmap to the same map, but it may be overriden
    // by the game startup or another console command
    Cvar_Set(c!("nextmap"), c!("map_restart 0"));
    //	Cvar_Set( "nextmap", va("map %s", server) );

    // wipe the entire per-level structure
    SV_ClearServer();
    for i in 0..MAX_CONFIGSTRINGS as usize {
        sv.configstrings[i] = CopyString(c!(""));
    }

    // make sure we are not paused
    Cvar_Set(c!("cl_paused"), c!("0"));

    // get a new checksum feed and restart the file system
    srand(Com_Milliseconds() as u32);
    let r1 = rand();
    let r2 = rand();
    sv.checksumFeed = ((r1 << 16) ^ r2) ^ Com_Milliseconds();
    FS_Restart(sv.checksumFeed);

    CM_LoadMap(va!(c!("maps/%s.bsp"), server), 0, &mut checksum);

    // set serverinfo visible name
    Cvar_Set(c!("mapname"), server);

    Cvar_Set(c!("sv_mapChecksum"), va!(c!("%i"), checksum));

    // serverid should be different each time
    sv.serverId = com_frameTime;
    sv.restartedServerId = sv.serverId; // I suppose the init here is just to be safe
    sv.checksumFeedServerId = sv.serverId;
    Cvar_Set(c!("sv_serverid"), va!(c!("%i"), sv.serverId));

    // clear physics interaction links
    SV_ClearWorld();

    // media configstring setting should be done during
    // the loading stage, so connected clients don't have
    // to load during actual gameplay
    sv.state = SS_LOADING;

    // load and spawn all other entities
    SV_InitGameProgs();

    // don't allow a map_restart if game is modified
    sv_gametype.get().set_modified(false);

    // run a few frames to allow everything to settle
    for _i in 0..3 {
        vm_call(gvm, GAME_RUN_FRAME as c_int, &[svs.time]);
        SV_BotFrame(svs.time);
        svs.time = svs.time.wrapping_add(100);
    }

    // create a baseline for more efficient communications
    SV_CreateBaseline();

    for i in 0..sv_maxclients.get().integer() {
        let cl = svs.clients.offset(i as isize);
        // send the new gamestate to all connected clients
        if (*cl).state >= CS_CONNECTED {
            if (*cl).netchan.remoteAddress.type_ == NA_BOT {
                if killBots != 0 {
                    SV_DropClient(cl, c!(""));
                    continue;
                }
                isBot = 1;
            } else {
                isBot = 0;
            }

            // connect the client again
            let denied = { let r = vm_call(gvm, GAME_CLIENT_CONNECT as c_int, &[i, 0 as c_int, isBot]); (*gvm).explicit_arg_string(r) }; // firstTime = qfalse
            if !denied.is_null() {
                // this generally shouldn't happen, because the client
                // was connected before the level change
                SV_DropClient(cl, denied);
            } else if isBot == 0 {
                // when we get the next packet from a connected client,
                // the new gamestate will be sent
                (*cl).state = CS_CONNECTED;
            } else {
                let client = &mut *cl;
                client.state = CS_ACTIVE;
                let ent = SV_GentityNum(i);
                (*ent).s.number = i;
                client.gentity = ent;

                client.deltaMessage = -1;
                client.nextSnapshotTime = svs.time; // generate a snapshot immediately

                vm_call(gvm, GAME_CLIENT_BEGIN as c_int, &[i]);
            }
        }
    }

    // run another frame to allow things to look at all the players
    vm_call(gvm, GAME_RUN_FRAME as c_int, &[svs.time]);
    SV_BotFrame(svs.time);
    svs.time = svs.time.wrapping_add(100);

    if sv_pure.get().integer() != 0 {
        // the server sends these to the clients so they will only
        // load pk3s also loaded at the server
        let mut p = FS_LoadedPakChecksums();
        Cvar_Set(c!("sv_paks"), p);
        if strlen(p) == 0 {
            com_printf!(c!("WARNING: sv_pure set but no PK3 files loaded\n"));
        }
        p = FS_LoadedPakNames();
        Cvar_Set(c!("sv_pakNames"), p);

        // if a dedicated pure server we need to touch the cgame because it could be in a
        // seperate pk3 file and the client will need to load the latest cgame.qvm
        if com_dedicated.get().integer() != 0 {
            SV_TouchCGame();
        }
    } else {
        Cvar_Set(c!("sv_paks"), c!(""));
        Cvar_Set(c!("sv_pakNames"), c!(""));
    }
    // the server sends these to the clients so they can figure
    // out which pk3s should be auto-downloaded
    let mut p = FS_ReferencedPakChecksums();
    Cvar_Set(c!("sv_referencedPaks"), p);
    p = FS_ReferencedPakNames();
    Cvar_Set(c!("sv_referencedPakNames"), p);

    // save systeminfo and serverinfo strings
    let si = addr_of_mut!(systemInfo) as *mut c_char;
    Q_strncpyz(si, Cvar_InfoString_Big(CVAR_SYSTEMINFO), 16384);
    cvar_modifiedFlags &= !CVAR_SYSTEMINFO;
    SV_SetConfigstring(CS_SYSTEMINFO, si);

    SV_SetConfigstring(CS_SERVERINFO, Cvar_InfoString(CVAR_SERVERINFO));
    cvar_modifiedFlags &= !CVAR_SERVERINFO;

    // any media configstring setting now should issue a warning
    // and any configstring changes should be reliably transmitted
    // to all clients
    sv.state = SS_GAME;

    // send a heartbeat now so the master will get up to date info
    SV_Heartbeat_f();

    Hunk_SetMark();

    com_printf!(c!("-----------------------------------\n"));
}

/// Only called at main exe startup, not for each game
pub unsafe extern "C" fn SV_Init() {
    SV_AddOperatorCommands();

    // serverinfo vars
    Cvar_Get(c!("dmflags"), c!("0"), CVAR_SERVERINFO);
    Cvar_Get(c!("fraglimit"), c!("20"), CVAR_SERVERINFO);
    Cvar_Get(c!("timelimit"), c!("0"), CVAR_SERVERINFO);
    sv_gametype.set(CvarRef::from_ptr(Cvar_Get(c!("g_gametype"), c!("0"), CVAR_SERVERINFO | CVAR_LATCH)));
    Cvar_Get(c!("sv_keywords"), c!(""), CVAR_SERVERINFO);
    Cvar_Get(c!("protocol"), va!(c!("%i"), PROTOCOL_VERSION), CVAR_SERVERINFO | CVAR_ROM);
    sv_mapname.set(CvarRef::from_ptr(Cvar_Get(c!("mapname"), c!("nomap"), CVAR_SERVERINFO | CVAR_ROM)));
    sv_privateClients.set(CvarRef::from_ptr(Cvar_Get(c!("sv_privateClients"), c!("0"), CVAR_SERVERINFO)));
    sv_hostname.set(CvarRef::from_ptr(Cvar_Get(c!("sv_hostname"), c!("noname"), CVAR_SERVERINFO | CVAR_ARCHIVE)));
    sv_maxclients.set(CvarRef::from_ptr(Cvar_Get(c!("sv_maxclients"), c!("8"), CVAR_SERVERINFO | CVAR_LATCH)));

    sv_maxRate.set(CvarRef::from_ptr(Cvar_Get(c!("sv_maxRate"), c!("0"), CVAR_ARCHIVE | CVAR_SERVERINFO)));
    sv_minPing.set(CvarRef::from_ptr(Cvar_Get(c!("sv_minPing"), c!("0"), CVAR_ARCHIVE | CVAR_SERVERINFO)));
    sv_maxPing.set(CvarRef::from_ptr(Cvar_Get(c!("sv_maxPing"), c!("0"), CVAR_ARCHIVE | CVAR_SERVERINFO)));
    sv_floodProtect.set(CvarRef::from_ptr(Cvar_Get(c!("sv_floodProtect"), c!("1"), CVAR_ARCHIVE | CVAR_SERVERINFO)));

    // systeminfo
    Cvar_Get(c!("sv_cheats"), c!("1"), CVAR_SYSTEMINFO | CVAR_ROM);
    sv_serverid.set(CvarRef::from_ptr(Cvar_Get(c!("sv_serverid"), c!("0"), CVAR_SYSTEMINFO | CVAR_ROM)));
    // #ifndef DLL_ONLY: the build never defines it
    sv_pure.set(CvarRef::from_ptr(Cvar_Get(c!("sv_pure"), c!("1"), CVAR_SYSTEMINFO)));
    Cvar_Get(c!("sv_paks"), c!(""), CVAR_SYSTEMINFO | CVAR_ROM);
    Cvar_Get(c!("sv_pakNames"), c!(""), CVAR_SYSTEMINFO | CVAR_ROM);
    Cvar_Get(c!("sv_referencedPaks"), c!(""), CVAR_SYSTEMINFO | CVAR_ROM);
    Cvar_Get(c!("sv_referencedPakNames"), c!(""), CVAR_SYSTEMINFO | CVAR_ROM);

    // server vars
    sv_rconPassword.set(CvarRef::from_ptr(Cvar_Get(c!("rconPassword"), c!(""), CVAR_TEMP)));
    sv_privatePassword.set(CvarRef::from_ptr(Cvar_Get(c!("sv_privatePassword"), c!(""), CVAR_TEMP)));
    sv_fps.set(CvarRef::from_ptr(Cvar_Get(c!("sv_fps"), c!("20"), CVAR_TEMP)));
    sv_timeout.set(CvarRef::from_ptr(Cvar_Get(c!("sv_timeout"), c!("200"), CVAR_TEMP)));
    sv_zombietime.set(CvarRef::from_ptr(Cvar_Get(c!("sv_zombietime"), c!("2"), CVAR_TEMP)));
    Cvar_Get(c!("nextmap"), c!(""), CVAR_TEMP);

    sv_allowDownload.set(CvarRef::from_ptr(Cvar_Get(c!("sv_allowDownload"), c!("0"), CVAR_SERVERINFO)));
    sv_master[0].set(CvarRef::from_ptr(Cvar_Get(c!("sv_master1"), MASTER_SERVER_NAME.as_ptr() as *const c_char, 0)));
    sv_master[1].set(CvarRef::from_ptr(Cvar_Get(c!("sv_master2"), c!(""), CVAR_ARCHIVE)));
    sv_master[2].set(CvarRef::from_ptr(Cvar_Get(c!("sv_master3"), c!(""), CVAR_ARCHIVE)));
    sv_master[3].set(CvarRef::from_ptr(Cvar_Get(c!("sv_master4"), c!(""), CVAR_ARCHIVE)));
    sv_master[4].set(CvarRef::from_ptr(Cvar_Get(c!("sv_master5"), c!(""), CVAR_ARCHIVE)));
    sv_reconnectlimit.set(CvarRef::from_ptr(Cvar_Get(c!("sv_reconnectlimit"), c!("3"), 0)));
    sv_showloss.set(CvarRef::from_ptr(Cvar_Get(c!("sv_showloss"), c!("0"), 0)));
    sv_padPackets.set(CvarRef::from_ptr(Cvar_Get(c!("sv_padPackets"), c!("0"), 0)));
    sv_killserver.set(CvarRef::from_ptr(Cvar_Get(c!("sv_killserver"), c!("0"), 0)));
    sv_mapChecksum.set(CvarRef::from_ptr(Cvar_Get(c!("sv_mapChecksum"), c!(""), CVAR_ROM)));
    sv_lanForceRate.set(CvarRef::from_ptr(Cvar_Get(c!("sv_lanForceRate"), c!("1"), CVAR_ARCHIVE)));
    sv_strictAuth.set(CvarRef::from_ptr(Cvar_Get(c!("sv_strictAuth"), c!("1"), CVAR_ARCHIVE)));

    // initialize bot cvars so they are listed and can be set before loading the botlib
    SV_BotInitCvars();

    // init the botlib here because we need the pre-compiler in the UI
    SV_BotInitBotLib();
}

/// Used by SV_Shutdown to send a final message to all
/// connected clients before the server goes down.  The messages are sent immediately,
/// not just stuck on the outgoing message list, because the server is going
/// to totally exit after returning from this function.
pub(crate) unsafe fn SV_FinalMessage(message: *mut c_char) {
    // send it twice, ignoring rate
    for _j in 0..2 {
        let mut cl = svs.clients;
        for _i in 0..sv_maxclients.get().integer() {
            if (*cl).state >= CS_CONNECTED {
                // don't send a disconnect to a local client
                if (*cl).netchan.remoteAddress.type_ != NA_LOOPBACK {
                    SV_SendServerCommand!(cl, c!("print \"%s\""), message);
                    SV_SendServerCommand!(cl, c!("disconnect"));
                }
                // force a snapshot to be sent
                (*cl).nextSnapshotTime = -1;
                SV_SendClientSnapshot(cl);
            }
            cl = cl.add(1);
        }
    }
}

/// Called when each game quits,
/// before Sys_Quit or Sys_Error
pub unsafe extern "C" fn SV_Shutdown(finalmsg: *mut c_char) {
    if com_sv_running.try_get().is_none() || com_sv_running.get().integer() == 0 {
        return;
    }

    com_printf!(c!("----- Server Shutdown -----\n"));

    if !svs.clients.is_null() && com_errorEntered == 0 {
        SV_FinalMessage(finalmsg);
    }

    SV_RemoveOperatorCommands();
    SV_MasterShutdown();
    SV_ShutdownGameProgs();

    // free current level
    SV_ClearServer();

    // free server static data
    if !svs.clients.is_null() {
        Z_Free(svs.clients as *mut c_void);
    }
    write_bytes(addr_of_mut!(svs), 0, 1);

    Cvar_Set(c!("sv_running"), c!("0"));
    Cvar_Set(c!("ui_singlePlayerActive"), c!("0"));

    com_printf!(c!("---------------------------\n"));

    // disconnect any local clients
    CL_Disconnect(0);
}
