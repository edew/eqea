//! ui_servers2.c: the multiplayer menu (server browser).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

use super::*;

/*
=======================================================================

MULTIPLAYER MENU (SERVER BROWSER)

=======================================================================
*/

const MAX_GLOBALSERVERS: usize = 128;
const MAX_PINGREQUESTS: c_int = 32;
const MAX_ADDRESSLENGTH: c_int = 64;
const MAX_HOSTNAMELENGTH: c_int = 22;
const MAX_MAPNAMELENGTH: c_int = 16;
const MAX_LISTBOXITEMS: usize = 128;
const MAX_LOCALSERVERS: usize = 128;
const MAX_STATUSLENGTH: c_int = 64;
const MAX_LISTBOXWIDTH: c_int = 68;

const ART_BACK0: *const c_char = c!("menu/art/back_0");
const ART_BACK1: *const c_char = c!("menu/art/back_1");
const ART_CREATE0: *const c_char = c!("menu/art/create_0");
const ART_CREATE1: *const c_char = c!("menu/art/create_1");
const ART_SPECIFY0: *const c_char = c!("menu/art/specify_0");
const ART_SPECIFY1: *const c_char = c!("menu/art/specify_1");
const ART_REFRESH0: *const c_char = c!("menu/art/refresh_0");
const ART_REFRESH1: *const c_char = c!("menu/art/refresh_1");
const ART_CONNECT0: *const c_char = c!("menu/art/fight_0");
const ART_CONNECT1: *const c_char = c!("menu/art/fight_1");
const ART_ARROWS0: *const c_char = c!("menu/art/arrows_vert_0");
const ART_ARROWS_UP: *const c_char = c!("menu/art/arrows_vert_top");
const ART_ARROWS_DOWN: *const c_char = c!("menu/art/arrows_vert_bot");
const ART_UNKNOWNMAP: *const c_char = c!("menu/art/unknownmap");
const ART_REMOVE0: *const c_char = c!("menu/art/delete_0");
const ART_REMOVE1: *const c_char = c!("menu/art/delete_1");
const ART_PUNKBUSTER: *const c_char = c!("menu/art/pblogo");

const ID_MASTER: c_int = 10;
const ID_GAMETYPE: c_int = 11;
const ID_SORTKEY: c_int = 12;
const ID_SHOW_FULL: c_int = 13;
const ID_SHOW_EMPTY: c_int = 14;
const ID_LIST: c_int = 15;
const ID_SCROLL_UP: c_int = 16;
const ID_SCROLL_DOWN: c_int = 17;
const ID_BACK: c_int = 18;
const ID_REFRESH: c_int = 19;
const ID_SPECIFY: c_int = 20;
const ID_CREATE: c_int = 21;
const ID_CONNECT: c_int = 22;
const ID_REMOVE: c_int = 23;
const ID_PUNKBUSTER: c_int = 24;

const AS_LOCAL: c_int = 0;
const AS_MPLAYER: c_int = 1;
const AS_GLOBAL: c_int = 2;
const AS_FAVORITES: c_int = 3;

const SORT_HOST: c_int = 0;
const SORT_MAP: c_int = 1;
const SORT_CLIENTS: c_int = 2;
const SORT_GAME: c_int = 3;
const SORT_PING: c_int = 4;

const GAMES_ALL: c_int = 0;
const GAMES_FFA: c_int = 1;
const GAMES_TEAMPLAY: c_int = 2;
const GAMES_TOURNEY: c_int = 3;
const GAMES_CTF: c_int = 4;

#[used]
static master_items: Table<[*const c_char; 4]> = Table([c!("Local"), c!("Internet"), c!("Favorites"), null()]);

#[used]
static servertype_items: Table<[*const c_char; 6]> =
    Table([c!("All"), c!("Free For All"), c!("Team Deathmatch"), c!("Tournament"), c!("Capture the Flag"), null()]);

#[used]
static sortkey_items: Table<[*const c_char; 6]> =
    Table([c!("Server Name"), c!("Map Name"), c!("Open Player Spots"), c!("Game Type"), c!("Ping Time"), null()]);

#[used]
static gamenames: Table<[*mut c_char; 14]> = Table([
    c!("DM ") as *mut c_char,            // deathmatch
    c!("1v1") as *mut c_char,            // tournament
    c!("SP ") as *mut c_char,            // single player
    c!("Team DM") as *mut c_char,        // team deathmatch
    c!("CTF") as *mut c_char,            // capture the flag
    c!("One Flag CTF") as *mut c_char,   // one flag ctf
    c!("OverLoad") as *mut c_char,       // Overload
    c!("Harvester") as *mut c_char,      // Harvester
    c!("Rocket Arena 3") as *mut c_char, // Rocket Arena 3
    c!("Q3F") as *mut c_char,            // Q3F
    c!("Urban Terror") as *mut c_char,   // Urban Terror
    c!("OSP") as *mut c_char,            // Orange Smoothie Productions
    c!("???") as *mut c_char,            // unknown
    null_mut(),
]);

#[used]
static netnames: Table<[*mut c_char; 4]> =
    Table([c!("???") as *mut c_char, c!("UDP") as *mut c_char, c!("IPX") as *mut c_char, null_mut()]);

const QUAKE3WORLD_MESSAGE: &[u8] = b"Visit www.quake3world.com - News, Community, Events, Files\0";
#[used]
static quake3worldMessage: [c_char; QUAKE3WORLD_MESSAGE.len()] = {
    let mut a = [0 as c_char; QUAKE3WORLD_MESSAGE.len()];
    let mut i = 0;
    while i < a.len() {
        a[i] = QUAKE3WORLD_MESSAGE[i] as c_char;
        i += 1;
    }
    a
};

#[used]
pub static punkbuster_items: Table<[*const c_char; 3]> = Table([c!("Disabled"), c!("Enabled"), null()]);

#[used]
pub static punkbuster_msg: Table<[*const c_char; 5]> =
    Table([c!("PunkBuster will be"), c!("disabled the next time"), c!("Quake III Arena"), c!("is started."), null()]);

#[repr(C)]
#[derive(Copy, Clone)]
struct pinglist_t {
    adrstr: [c_char; MAX_ADDRESSLENGTH as usize],
    start: c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct servernode_t {
    adrstr: [c_char; MAX_ADDRESSLENGTH as usize],
    hostname: [c_char; MAX_HOSTNAMELENGTH as usize + 3],
    mapname: [c_char; MAX_MAPNAMELENGTH as usize],
    numclients: c_int,
    maxclients: c_int,
    pingtime: c_int,
    gametype: c_int,
    gamename: [c_char; 12],
    nettype: c_int,
    minPing: c_int,
    maxPing: c_int,
    bPB: qboolean,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct table_t {
    buff: [c_char; MAX_LISTBOXWIDTH as usize],
    /// the row's server: ui.servers.lists[list].nodes[node]
    list: usize,
    node: usize,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct arenaservers_t {
    pub menu: menuframework_s,
    /// ArenaServers_MenuInit's statusbuffer
    statusbuffer: [c_char; MAX_STATUSLENGTH as usize],
    /// ArenaServers_UpdatePicture's picname
    picname: [c_char; 64],

    banner: menutext_s,

    master: menulist_s,
    gametype: menulist_s,
    sortkey: menulist_s,
    showfull: menuradiobutton_s,
    showempty: menuradiobutton_s,

    list: menulist_s,
    mappic: menubitmap_s,
    arrows: menubitmap_s,
    up: menubitmap_s,
    down: menubitmap_s,
    status: menutext_s,
    statusbar: menutext_s,

    remove: menubitmap_s,
    back: menubitmap_s,
    refresh: menubitmap_s,
    specify: menubitmap_s,
    create: menubitmap_s,
    go: menubitmap_s,

    pinglist: [pinglist_t; MAX_PINGREQUESTS as usize],
    table: [table_t; MAX_LISTBOXITEMS],
    items: [*mut c_char; MAX_LISTBOXITEMS],
    numqueriedservers: c_int,
    /// the list shown: an index into Servers::lists
    shown: usize,
    currentping: c_int,
    refreshservers: qboolean,
    nextpingtime: c_int,
    maxservers: c_int,
    refreshtime: c_int,
    favoriteaddresses: [[c_char; MAX_ADDRESSLENGTH as usize]; MAX_FAVORITESERVERS as usize],
    numfavoriteaddresses: c_int,

    punkbuster: menulist_s,
    pblogo: menubitmap_s,
}

/// One server list (the C's g_<name>serverlist and g_num<name>servers)
pub struct ServerList {
    nodes: Vec<servernode_t>,
    num: c_int,
}

/// Servers::lists' indexes: the list arenaservers_t shows (the C pointed
/// at the list and its count)
const LIST_GLOBAL: usize = 0;
const LIST_LOCAL: usize = 1;
const LIST_FAVORITE: usize = 2;
const LIST_MPLAYER: usize = 3;

/// The server lists (kept between visits of the browser) and its filters
pub struct Servers {
    lists: Vec<ServerList>,
    g_servertype: c_int,
    g_gametype: c_int,
    g_sortkey: c_int,
    g_emptyservers: c_int,
    g_fullservers: c_int,
}

impl Servers {
    pub const fn new() -> Servers {
        Servers { lists: Vec::new(), g_servertype: 0, g_gametype: 0, g_sortkey: 0, g_emptyservers: 0, g_fullservers: 0 }
    }

    /// The lists at their C sizes, zeroed as the C's statics start (once
    /// per load: they outlive UI_Init)
    pub fn alloc(&mut self) {
        if self.lists.is_empty() {
            let list = |n: usize| ServerList { nodes: (0..n).map(|_| unsafe { std::mem::zeroed() }).collect(), num: 0 };
            self.lists = vec![
                list(MAX_GLOBALSERVERS),
                list(MAX_LOCALSERVERS),
                list(MAX_FAVORITESERVERS as usize),
                list(MAX_GLOBALSERVERS),
            ];
        }
    }
}

/*
=================
ArenaServers_MaxPing
=================
*/
fn ArenaServers_MaxPing() -> c_int {
    let mut maxPing = c_ftoi(trap_Cvar_VariableValue(c"cl_maxPing"));
    if maxPing < 100 {
        maxPing = 100;
    }
    maxPing
}

/*
=================
ArenaServers_Compare
=================
*/
/// `sortkey`: g_sortkey, as an address
unsafe extern "C-unwind" fn ArenaServers_Compare(
    arg1: *const c_void,
    arg2: *const c_void,
    sortkey: *mut c_void,
) -> c_int {
    let t1 = &*(arg1 as *const servernode_t);
    let t2 = &*(arg2 as *const servernode_t);

    match sortkey as c_int {
        SORT_HOST => return Q_stricmp(t1.hostname.as_ptr(), t2.hostname.as_ptr()),

        SORT_MAP => return Q_stricmp(t1.mapname.as_ptr(), t2.mapname.as_ptr()),

        SORT_CLIENTS => {
            let mut f1 = t1.maxclients.wrapping_sub(t1.numclients) as f32;
            if f1 < 0.0 {
                f1 = 0.0;
            }

            let mut f2 = t2.maxclients.wrapping_sub(t2.numclients) as f32;
            if f2 < 0.0 {
                f2 = 0.0;
            }

            if f1 < f2 {
                return 1;
            }
            if f1 == f2 {
                return 0;
            }
            return -1;
        }

        SORT_GAME => {
            if t1.gametype < t2.gametype {
                return -1;
            }
            if t1.gametype == t2.gametype {
                return 0;
            }
            return 1;
        }

        SORT_PING => {
            if t1.pingtime < t2.pingtime {
                return -1;
            }
            if t1.pingtime > t2.pingtime {
                return 1;
            }
            return Q_stricmp(t1.hostname.as_ptr(), t2.hostname.as_ptr());
        }
        _ => {}
    }

    0
}

/// `qsort( g_arenaservers.serverlist, *g_arenaservers.numservers, sizeof( servernode_t ), ArenaServers_Compare )`
unsafe fn ArenaServers_qsort(ui: &mut Ui, g_arenaservers: *mut arenaservers_t) {
    qsort_r(
        ui.servers.lists[(*g_arenaservers).shown].nodes.as_mut_ptr() as *mut c_void,
        ui.servers.lists[(*g_arenaservers).shown].num as usize,
        size_of::<servernode_t>(),
        Some(ArenaServers_Compare),
        ui.servers.g_sortkey as isize as *mut c_void,
    );
}

/*
=================
ArenaServers_Go
=================
*/
unsafe fn ArenaServers_Go(ui: &mut Ui, g_arenaservers: *mut arenaservers_t) {
    let g = &*g_arenaservers;
    // the C's NULL check was for a row the table never filled
    if g.list.curvalue < g.list.numitems {
        let row = &g.table[g.list.curvalue as usize];
        let servernode = &ui.servers.lists[row.list].nodes[row.node];
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, cstr_ptr(va!(c!("connect %s\n"), servernode.adrstr.as_ptr())));
    }
}

/*
=================
ArenaServers_UpdatePicture
=================
*/
unsafe fn ArenaServers_UpdatePicture(ui: &mut Ui, g_arenaservers: *mut arenaservers_t) {
    if (*g_arenaservers).list.numitems == 0 {
        (*g_arenaservers).mappic.generic.name = null_mut();
    } else {
        let row = &(*g_arenaservers).table[(*g_arenaservers).list.curvalue as usize];
        let servernode = &ui.servers.lists[row.list].nodes[row.node];
        com_sprintf!((*g_arenaservers).picname.as_mut_ptr(), 64, c!("levelshots/%s.tga"), servernode.mapname.as_ptr(),);
        (*g_arenaservers).mappic.generic.name = (*g_arenaservers).picname.as_mut_ptr();
    }

    // force shader update during draw
    (*g_arenaservers).mappic.shader = 0;
}

/*
=================
ArenaServers_UpdateMenu
=================
*/
unsafe fn ArenaServers_UpdateMenu(ui: &mut Ui, g_arenaservers: *mut arenaservers_t) {
    let g = &mut *addr_of_mut!((*g_arenaservers));

    if g.numqueriedservers > 0 {
        // servers found
        if g.refreshservers != 0 && g.currentping <= g.numqueriedservers {
            // show progress
            com_sprintf!(
                g.status.string,
                MAX_STATUSLENGTH,
                c!("%d of %d Arena Servers."),
                g.currentping,
                g.numqueriedservers,
            );
            g.statusbar.string = c!("Press SPACE to stop") as *mut c_char;
            ArenaServers_qsort(ui, g_arenaservers);
        } else {
            // all servers pinged - enable controls
            g.master.generic.flags &= !QMF_GRAYED;
            g.gametype.generic.flags &= !QMF_GRAYED;
            g.sortkey.generic.flags &= !QMF_GRAYED;
            g.showempty.generic.flags &= !QMF_GRAYED;
            g.showfull.generic.flags &= !QMF_GRAYED;
            g.list.generic.flags &= !QMF_GRAYED;
            g.refresh.generic.flags &= !QMF_GRAYED;
            g.go.generic.flags &= !QMF_GRAYED;
            g.punkbuster.generic.flags &= !QMF_GRAYED;

            // update status bar
            if ui.servers.g_servertype == AS_GLOBAL || ui.servers.g_servertype == AS_MPLAYER {
                g.statusbar.string = quake3worldMessage.as_ptr().cast_mut();
            } else {
                g.statusbar.string = c!("") as *mut c_char;
            }
        }
    } else {
        // no servers found
        if g.refreshservers != 0 {
            strcpy(g.status.string, c!("Scanning For Servers."));
            g.statusbar.string = c!("Press SPACE to stop") as *mut c_char;

            // disable controls during refresh
            g.master.generic.flags |= QMF_GRAYED;
            g.gametype.generic.flags |= QMF_GRAYED;
            g.sortkey.generic.flags |= QMF_GRAYED;
            g.showempty.generic.flags |= QMF_GRAYED;
            g.showfull.generic.flags |= QMF_GRAYED;
            g.list.generic.flags |= QMF_GRAYED;
            g.refresh.generic.flags |= QMF_GRAYED;
            g.go.generic.flags |= QMF_GRAYED;
            g.punkbuster.generic.flags |= QMF_GRAYED;
        } else {
            if g.numqueriedservers < 0 {
                strcpy(g.status.string, c!("No Response From Master Server."));
            } else {
                strcpy(g.status.string, c!("No Servers Found."));
            }

            // update status bar
            if ui.servers.g_servertype == AS_GLOBAL || ui.servers.g_servertype == AS_MPLAYER {
                g.statusbar.string = quake3worldMessage.as_ptr().cast_mut();
            } else {
                g.statusbar.string = c!("") as *mut c_char;
            }

            // end of refresh - set control state
            g.master.generic.flags &= !QMF_GRAYED;
            g.gametype.generic.flags &= !QMF_GRAYED;
            g.sortkey.generic.flags &= !QMF_GRAYED;
            g.showempty.generic.flags &= !QMF_GRAYED;
            g.showfull.generic.flags &= !QMF_GRAYED;
            g.list.generic.flags |= QMF_GRAYED;
            g.refresh.generic.flags &= !QMF_GRAYED;
            g.go.generic.flags |= QMF_GRAYED;
            g.punkbuster.generic.flags &= !QMF_GRAYED;
        }

        // zero out list box
        g.list.numitems = 0;
        g.list.curvalue = 0;
        g.list.top = 0;

        // update picture
        ArenaServers_UpdatePicture(ui, g_arenaservers);
        return;
    }

    // build list box strings - apply culling filters
    let count = ui.servers.lists[g.shown].num;
    let mut j: c_int = 0;
    let mut i: c_int = 0;
    while i < count {
        let sn = &ui.servers.lists[g.shown].nodes[i as usize];
        let tableptr = &mut g.table[j as usize];
        tableptr.list = g.shown;
        tableptr.node = i as usize;
        let buff = tableptr.buff.as_mut_ptr();

        'cull: {
            // can only cull valid results
            if ui.servers.g_emptyservers == 0 && sn.numclients == 0 {
                break 'cull;
            }

            if ui.servers.g_fullservers == 0 && sn.numclients == sn.maxclients {
                break 'cull;
            }

            match ui.servers.g_gametype {
                GAMES_ALL => {}

                GAMES_FFA => {
                    if sn.gametype != GT_FFA {
                        break 'cull;
                    }
                }

                GAMES_TEAMPLAY => {
                    if sn.gametype != GT_TEAM {
                        break 'cull;
                    }
                }

                GAMES_TOURNEY => {
                    if sn.gametype != GT_TOURNAMENT {
                        break 'cull;
                    }
                }

                GAMES_CTF => {
                    if sn.gametype != GT_CTF {
                        break 'cull;
                    }
                }
                _ => {}
            }

            let pingColor: *const c_char = if sn.pingtime < sn.minPing {
                S_COLOR_BLUE.as_ptr() as *const c_char
            } else if sn.maxPing != 0 && sn.pingtime > sn.maxPing {
                S_COLOR_BLUE.as_ptr() as *const c_char
            } else if sn.pingtime < 200 {
                S_COLOR_GREEN.as_ptr() as *const c_char
            } else if sn.pingtime < 400 {
                S_COLOR_YELLOW.as_ptr() as *const c_char
            } else {
                S_COLOR_RED.as_ptr() as *const c_char
            };

            com_sprintf!(
                buff,
                MAX_LISTBOXWIDTH,
                c!("%-20.20s %-12.12s %2d/%2d %-8.8s %3s %s%3d ^3%s"),
                sn.hostname.as_ptr(),
                sn.mapname.as_ptr(),
                sn.numclients,
                sn.maxclients,
                sn.gamename.as_ptr(),
                *netnames.as_ptr().offset(sn.nettype as isize),
                pingColor,
                sn.pingtime,
                if sn.bPB != 0 { c!("Yes") } else { c!("No") },
            );
            j += 1;
        }
        i += 1;
    }

    g.list.numitems = j;
    g.list.curvalue = 0;
    g.list.top = 0;

    // update picture
    ArenaServers_UpdatePicture(ui, g_arenaservers);
}

/*
=================
ArenaServers_Remove
=================
*/
unsafe fn ArenaServers_Remove(ui: &mut Ui, g_arenaservers: *mut arenaservers_t) {
    let g = &mut *addr_of_mut!((*g_arenaservers));
    let mut i: c_int;

    if g.list.numitems == 0 {
        return;
    }

    // remove selected item from display list
    // items are in scattered order due to sort and cull
    // perform delete on list box contents, resync all lists
    let row = g.table[g.list.curvalue as usize];
    let servernodeptr = addr_of!(ui.servers.lists[row.list].nodes[row.node]);

    // find address in master list
    i = 0;
    while i < g.numfavoriteaddresses {
        if Q_stricmp(g.favoriteaddresses[i as usize].as_ptr(), (*servernodeptr).adrstr.as_ptr()) == 0 {
            break;
        }
        i += 1;
    }

    // delete address from master list
    if i <= g.numfavoriteaddresses - 1 {
        if i < g.numfavoriteaddresses - 1 {
            // shift items up
            memcpy(
                g.favoriteaddresses.as_mut_ptr().offset(i as isize) as *mut c_void,
                g.favoriteaddresses.as_ptr().offset(i as isize + 1) as *const c_void,
                ((g.numfavoriteaddresses - i - 1) as usize).wrapping_mul(size_of::<c_int>()),
            );
        }
        g.numfavoriteaddresses -= 1;
    }

    // find address in server list
    i = 0;
    while i < ui.servers.lists[LIST_FAVORITE].num {
        if row.list == LIST_FAVORITE && row.node == i as usize {
            break;
        }
        i += 1;
    }

    // delete address from server list
    if i <= ui.servers.lists[LIST_FAVORITE].num - 1 {
        if i < ui.servers.lists[LIST_FAVORITE].num - 1 {
            // shift items up
            memcpy(
                addr_of_mut!(ui.servers.lists[LIST_FAVORITE].nodes[i as usize]) as *mut c_void,
                addr_of!(ui.servers.lists[LIST_FAVORITE].nodes[i as usize + 1]) as *const c_void,
                ((ui.servers.lists[LIST_FAVORITE].num - i - 1) as usize).wrapping_mul(size_of::<servernode_t>()),
            );
        }
        ui.servers.lists[LIST_FAVORITE].num -= 1;
    }

    g.numqueriedservers = g.numfavoriteaddresses;
    g.currentping = g.numfavoriteaddresses;
}

/*
=================
ArenaServers_Insert
=================
*/
unsafe fn ArenaServers_Insert(
    ui: &mut Ui,
    g_arenaservers: *mut arenaservers_t,
    adrstr: *const c_char,
    info: *const c_char,
    pingtime: c_int,
) {
    let g = &mut *addr_of_mut!((*g_arenaservers));

    if pingtime >= ArenaServers_MaxPing() && ui.servers.g_servertype != AS_FAVORITES {
        // slow global or local servers do not get entered
        return;
    }

    let servernodeptr: *mut servernode_t;
    if ui.servers.lists[g.shown].num >= g.maxservers {
        // list full;
        servernodeptr = ui.servers.lists[g.shown].nodes.as_mut_ptr().offset(ui.servers.lists[g.shown].num as isize - 1);
    } else {
        // next slot
        servernodeptr = ui.servers.lists[g.shown].nodes.as_mut_ptr().offset(ui.servers.lists[g.shown].num as isize);
        ui.servers.lists[g.shown].num += 1;
    }
    let sn = &mut *servernodeptr;

    Q_strncpyz(sn.adrstr.as_mut_ptr(), adrstr, MAX_ADDRESSLENGTH);

    Q_strncpyz(sn.hostname.as_mut_ptr(), Info_ValueForKey(info, c!("hostname")), MAX_HOSTNAMELENGTH);
    Q_CleanStr(sn.hostname.as_mut_ptr());
    Q_strupr(sn.hostname.as_mut_ptr());

    Q_strncpyz(sn.mapname.as_mut_ptr(), Info_ValueForKey(info, c!("mapname")), MAX_MAPNAMELENGTH);
    Q_CleanStr(sn.mapname.as_mut_ptr());
    Q_strupr(sn.mapname.as_mut_ptr());

    sn.numclients = atoi(Info_ValueForKey(info, c!("clients")));
    sn.maxclients = atoi(Info_ValueForKey(info, c!("sv_maxclients")));
    sn.pingtime = pingtime;
    sn.minPing = atoi(Info_ValueForKey(info, c!("minPing")));
    sn.maxPing = atoi(Info_ValueForKey(info, c!("maxPing")));
    sn.bPB = atoi(Info_ValueForKey(info, c!("punkbuster"))) as qboolean;

    /*
    s = Info_ValueForKey( info, "nettype" );
    for (i=0; ;i++)
    {
        if (!netnames[i])
        {
            servernodeptr->nettype = 0;
            break;
        }
        else if (!Q_stricmp( netnames[i], s ))
        {
            servernodeptr->nettype = i;
            break;
        }
    }
    */
    sn.nettype = atoi(Info_ValueForKey(info, c!("nettype")));

    let s = Info_ValueForKey(info, c!("game"));
    let mut i = atoi(Info_ValueForKey(info, c!("gametype")));
    if i < 0 {
        i = 0;
    } else if i > 11 {
        i = 12;
    }
    if *s != 0 {
        sn.gametype = i; //-1;
        Q_strncpyz(sn.gamename.as_mut_ptr(), s, 12);
    } else {
        sn.gametype = i;
        Q_strncpyz(sn.gamename.as_mut_ptr(), gamenames[i as usize], 12);
    }
}

/*
=================
ArenaServers_InsertFavorites

Insert nonresponsive address book entries into display lists.
=================
*/
pub unsafe fn ArenaServers_InsertFavorites(ui: &mut Ui, g_arenaservers: *mut arenaservers_t) {
    let mut info: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    // resync existing results with new or deleted cvars
    info[0] = 0;
    Info_SetValueForKey(info.as_mut_ptr(), c!("hostname"), c!("No Response"));
    let mut i: c_int = 0;
    while i < (*g_arenaservers).numfavoriteaddresses {
        // find favorite address in refresh list
        let mut j: c_int = 0;
        while j < ui.servers.lists[LIST_FAVORITE].num {
            if Q_stricmp(
                (*g_arenaservers).favoriteaddresses[i as usize].as_ptr(),
                ui.servers.lists[LIST_FAVORITE].nodes[j as usize].adrstr.as_ptr(),
            ) == 0
            {
                break;
            }
            j += 1;
        }

        if j >= ui.servers.lists[LIST_FAVORITE].num {
            // not in list, add it
            ArenaServers_Insert(
                ui,
                g_arenaservers,
                (*g_arenaservers).favoriteaddresses[i as usize].as_ptr(),
                info.as_ptr(),
                ArenaServers_MaxPing(),
            );
        }
        i += 1;
    }
}

/*
=================
ArenaServers_LoadFavorites

Load cvar address book entries into local lists.
=================
*/
pub unsafe fn ArenaServers_LoadFavorites(ui: &mut Ui, g_arenaservers: *mut arenaservers_t) {
    // (the C's emptyinfo is set and never read)
    let mut adrstr: [c_char; MAX_ADDRESSLENGTH as usize] = [0; MAX_ADDRESSLENGTH as usize];
    let mut found = qfalse;

    // copy the old
    let templist: Vec<servernode_t> = ui.servers.lists[LIST_FAVORITE].nodes.clone();
    let numtempitems = ui.servers.lists[LIST_FAVORITE].num;

    // clear the current for sync
    ui.servers.lists[LIST_FAVORITE].nodes.iter_mut().for_each(|n| *n = std::mem::zeroed());
    ui.servers.lists[LIST_FAVORITE].num = 0;

    // resync existing results with new or deleted cvars
    for i in 0..MAX_FAVORITESERVERS {
        trap_Cvar_VariableStringBuffer(cstr_ptr(va!(c!("server%d"), i + 1)), &mut adrstr[..MAX_ADDRESSLENGTH as usize]);
        if adrstr[0] == 0 {
            continue;
        }

        // quick sanity check to avoid slow domain name resolving
        // first character must be numeric
        if adrstr[0] < b'0' as c_char || adrstr[0] > b'9' as c_char {
            continue;
        }

        // favorite server addresses must be maintained outside refresh list
        // this mimics local and global netadr's stored in client
        // these can be fetched to fill ping list
        strcpy(
            (*g_arenaservers).favoriteaddresses[ui.servers.lists[LIST_FAVORITE].num as usize].as_mut_ptr(),
            adrstr.as_ptr(),
        );

        // find this server in the old list
        let mut j: c_int = 0;
        while j < numtempitems {
            if Q_stricmp(templist[j as usize].adrstr.as_ptr(), adrstr.as_ptr()) == 0 {
                break;
            }
            j += 1;
        }

        let fav = &mut ui.servers.lists[LIST_FAVORITE];
        let n = fav.num as usize;
        if j < numtempitems {
            // found server - add exisiting results
            fav.nodes[n] = templist[j as usize];
            found = qtrue;
        } else {
            // add new server
            Q_strncpyz(fav.nodes[n].adrstr.as_mut_ptr(), adrstr.as_ptr(), MAX_ADDRESSLENGTH);
            fav.nodes[n].pingtime = ArenaServers_MaxPing();
        }

        fav.num += 1;
    }

    (*g_arenaservers).numfavoriteaddresses = ui.servers.lists[LIST_FAVORITE].num;

    if found == 0 {
        // no results were found, reset server list
        // list will be automatically refreshed when selected
        ui.servers.lists[LIST_FAVORITE].num = 0;
    }
}

/*
=================
ArenaServers_StopRefresh
=================
*/
unsafe fn ArenaServers_StopRefresh(ui: &mut Ui, g_arenaservers: *mut arenaservers_t) {
    if (*g_arenaservers).refreshservers == 0 {
        // not currently refreshing
        return;
    }

    (*g_arenaservers).refreshservers = qfalse;

    if ui.servers.g_servertype == AS_FAVORITES {
        // nonresponsive favorites must be shown
        ArenaServers_InsertFavorites(ui, g_arenaservers);
    }

    // final tally
    if (*g_arenaservers).numqueriedservers >= 0 {
        (*g_arenaservers).currentping = ui.servers.lists[(*g_arenaservers).shown].num;
        (*g_arenaservers).numqueriedservers = ui.servers.lists[(*g_arenaservers).shown].num;
    }

    // sort
    ArenaServers_qsort(ui, g_arenaservers);

    ArenaServers_UpdateMenu(ui, g_arenaservers);
}

/*
=================
ArenaServers_DoRefresh
=================
*/
unsafe fn ArenaServers_DoRefresh(ui: &mut Ui, g_arenaservers: *mut arenaservers_t) {
    let g = &mut *addr_of_mut!((*g_arenaservers));
    let mut time: c_int = 0;
    let mut adrstr: [c_char; MAX_ADDRESSLENGTH as usize] = [0; MAX_ADDRESSLENGTH as usize];
    let mut info: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    if ui.uis.realtime < g.refreshtime {
        if ui.servers.g_servertype != AS_FAVORITES {
            if ui.servers.g_servertype == AS_LOCAL {
                if trap_LAN_GetServerCount(ui.servers.g_servertype) == 0 {
                    return;
                }
            }
            if trap_LAN_GetServerCount(ui.servers.g_servertype) < 0 {
                // still waiting for response
                return;
            }
        }
    }

    if ui.uis.realtime < g.nextpingtime {
        // wait for time trigger
        return;
    }

    // trigger at 10Hz intervals
    g.nextpingtime = ui.uis.realtime.wrapping_add(10);

    // process ping results
    let maxPing = ArenaServers_MaxPing();
    for i in 0..MAX_PINGREQUESTS {
        trap_LAN_GetPing(i, &mut adrstr[..MAX_ADDRESSLENGTH as usize], &mut time);
        if adrstr[0] == 0 {
            // ignore empty or pending pings
            continue;
        }

        // find ping result in our local list
        let mut j: c_int = 0;
        while j < MAX_PINGREQUESTS {
            if Q_stricmp(adrstr.as_ptr(), g.pinglist[j as usize].adrstr.as_ptr()) == 0 {
                break;
            }
            j += 1;
        }

        if j < MAX_PINGREQUESTS {
            // found it
            if time == 0 {
                time = ui.uis.realtime.wrapping_sub(g.pinglist[j as usize].start);
                if time < maxPing {
                    // still waiting
                    continue;
                }
            }

            if time > maxPing {
                // stale it out
                info[0] = 0;
                time = maxPing;
            } else {
                trap_LAN_GetPingInfo(i, &mut info[..MAX_INFO_STRING as usize]);
            }

            // insert ping results
            ArenaServers_Insert(ui, g_arenaservers, adrstr.as_ptr(), info.as_ptr(), time);

            // clear this query from internal list
            g.pinglist[j as usize].adrstr[0] = 0;
        }

        // clear this query from external list
        trap_LAN_ClearPing(i);
    }

    // get results of servers query
    // counts can increase as servers respond
    if ui.servers.g_servertype == AS_FAVORITES {
        g.numqueriedservers = g.numfavoriteaddresses;
    } else {
        g.numqueriedservers = trap_LAN_GetServerCount(ui.servers.g_servertype);
    }

    //	if (g_arenaservers.numqueriedservers > g_arenaservers.maxservers)
    //		g_arenaservers.numqueriedservers = g_arenaservers.maxservers;

    // send ping requests in reasonable bursts
    // iterate ping through all found servers
    let mut i: c_int = 0;
    while i < MAX_PINGREQUESTS && g.currentping < g.numqueriedservers {
        if trap_LAN_GetPingQueueCount() >= MAX_PINGREQUESTS {
            // ping queue is full
            break;
        }

        // find empty slot
        let mut j: c_int = 0;
        while j < MAX_PINGREQUESTS {
            if g.pinglist[j as usize].adrstr[0] == 0 {
                break;
            }
            j += 1;
        }

        if j >= MAX_PINGREQUESTS {
            // no empty slots available yet - wait for timeout
            break;
        }

        // get an address to ping
        if ui.servers.g_servertype == AS_FAVORITES {
            strcpy(adrstr.as_mut_ptr(), (*g.favoriteaddresses.as_ptr().offset(g.currentping as isize)).as_ptr());
        } else {
            trap_LAN_GetServerAddressString(
                ui.servers.g_servertype,
                g.currentping,
                &mut adrstr[..MAX_ADDRESSLENGTH as usize],
            );
        }

        strcpy(g.pinglist[j as usize].adrstr.as_mut_ptr(), adrstr.as_ptr());
        g.pinglist[j as usize].start = ui.uis.realtime;

        trap_Cmd_ExecuteText(EXEC_NOW as c_int, cstr_ptr(va!(c!("ping %s\n"), adrstr.as_ptr())));

        // advance to next server
        g.currentping += 1;
        i += 1;
    }

    if trap_LAN_GetPingQueueCount() == 0 {
        // all pings completed
        ArenaServers_StopRefresh(ui, g_arenaservers);
        return;
    }

    // update the user interface with ping status
    ArenaServers_UpdateMenu(ui, g_arenaservers);
}

/*
=================
ArenaServers_StartRefresh
=================
*/
unsafe fn ArenaServers_StartRefresh(ui: &mut Ui, g_arenaservers: *mut arenaservers_t) {
    let g = &mut *addr_of_mut!((*g_arenaservers));
    let i: c_int;
    let mut myargs: [c_char; 32] = [0; 32];
    let mut protocol: [c_char; 32] = [0; 32];

    memset(
        ui.servers.lists[g.shown].nodes.as_mut_ptr() as *mut c_void,
        0,
        (g.maxservers as usize).wrapping_mul(size_of::<table_t>()),
    );

    for i in 0..MAX_PINGREQUESTS {
        g.pinglist[i as usize].adrstr[0] = 0;
        trap_LAN_ClearPing(i);
    }

    g.refreshservers = qtrue;
    g.currentping = 0;
    g.nextpingtime = 0;
    ui.servers.lists[g.shown].num = 0;
    g.numqueriedservers = 0;

    // allow max 5 seconds for responses
    g.refreshtime = ui.uis.realtime.wrapping_add(5000);

    // place menu in zeroed state
    ArenaServers_UpdateMenu(ui, g_arenaservers);

    if ui.servers.g_servertype == AS_LOCAL {
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, c"localservers\n");
        return;
    }

    if ui.servers.g_servertype == AS_GLOBAL || ui.servers.g_servertype == AS_MPLAYER {
        if ui.servers.g_servertype == AS_GLOBAL {
            i = 0;
        } else {
            i = 1;
        }

        match (*g_arenaservers).gametype.curvalue {
            GAMES_FFA => {
                strcpy(myargs.as_mut_ptr(), c!(" ffa"));
            }

            GAMES_TEAMPLAY => {
                strcpy(myargs.as_mut_ptr(), c!(" team"));
            }

            GAMES_TOURNEY => {
                strcpy(myargs.as_mut_ptr(), c!(" tourney"));
            }

            GAMES_CTF => {
                strcpy(myargs.as_mut_ptr(), c!(" ctf"));
            }

            // GAMES_ALL and default
            _ => {
                myargs[0] = 0;
            }
        }

        if ui.servers.g_emptyservers != 0 {
            strcat(myargs.as_mut_ptr(), c!(" empty"));
        }

        if ui.servers.g_fullservers != 0 {
            strcat(myargs.as_mut_ptr(), c!(" full"));
        }

        protocol[0] = 0;
        trap_Cvar_VariableStringBuffer(c"debug_protocol", &mut protocol);
        if strlen(protocol.as_ptr()) != 0 {
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                cstr_ptr(va!(c!("globalservers %d %s%s\n"), i, protocol.as_ptr(), myargs.as_ptr())),
            );
        } else {
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                cstr_ptr(va!(
                    c!("globalservers %d %d%s\n"),
                    i,
                    c_ftoi(trap_Cvar_VariableValue(c"protocol")),
                    myargs.as_ptr(),
                )),
            );
        }
    }
}

/*
=================
ArenaServers_SaveChanges
=================
*/
pub unsafe fn ArenaServers_SaveChanges(g_arenaservers: *mut arenaservers_t) {
    let mut i: c_int = 0;
    while i < (*g_arenaservers).numfavoriteaddresses {
        trap_Cvar_Set(
            cstr_ptr(va!(c!("server%d"), i + 1)),
            cstr_ptr((*g_arenaservers).favoriteaddresses[i as usize].as_ptr()),
        );
        i += 1;
    }

    while i < MAX_FAVORITESERVERS {
        trap_Cvar_Set(cstr_ptr(va!(c!("server%d"), i + 1)), c"");
        i += 1;
    }
}

/*
=================
ArenaServers_Sort
=================
*/
pub unsafe fn ArenaServers_Sort(ui: &mut Ui, g_arenaservers: *mut arenaservers_t, type_: c_int) {
    if ui.servers.g_sortkey == type_ {
        return;
    }

    ui.servers.g_sortkey = type_;
    ArenaServers_qsort(ui, g_arenaservers);
}

/*
=================
ArenaServers_SetType
=================
*/
pub unsafe fn ArenaServers_SetType(ui: &mut Ui, g_arenaservers: *mut arenaservers_t, type_: c_int) {
    let g = &mut *addr_of_mut!((*g_arenaservers));

    if ui.servers.g_servertype == type_ {
        return;
    }

    ui.servers.g_servertype = type_;

    match type_ {
        AS_GLOBAL => {
            g.remove.generic.flags |= QMF_INACTIVE | QMF_HIDDEN;
            g.shown = LIST_GLOBAL;
            g.maxservers = MAX_GLOBALSERVERS as c_int;
        }

        AS_FAVORITES => {
            g.remove.generic.flags &= !(QMF_INACTIVE | QMF_HIDDEN);
            g.shown = LIST_FAVORITE;
            g.maxservers = MAX_FAVORITESERVERS;
        }

        AS_MPLAYER => {
            g.remove.generic.flags |= QMF_INACTIVE | QMF_HIDDEN;
            g.shown = LIST_MPLAYER;
            g.maxservers = MAX_GLOBALSERVERS as c_int;
        }

        // AS_LOCAL and default
        _ => {
            g.remove.generic.flags |= QMF_INACTIVE | QMF_HIDDEN;
            g.shown = LIST_LOCAL;
            g.maxservers = MAX_LOCALSERVERS as c_int;
        }
    }

    if ui.servers.lists[g.shown].num == 0 {
        ArenaServers_StartRefresh(ui, g_arenaservers);
    } else {
        // avoid slow operation, use existing results
        g.currentping = ui.servers.lists[g.shown].num;
        g.numqueriedservers = ui.servers.lists[g.shown].num;
        ArenaServers_UpdateMenu(ui, g_arenaservers);
    }
    strcpy(g.status.string, c!("hit refresh to update"));
}

/*
=================
PunkBuster_Confirm
=================
*/
unsafe fn Punkbuster_ConfirmEnable(ui: &mut Ui, result: qboolean) {
    let g_arenaservers: *mut arenaservers_t = ui.menu::<arenaservers_t>();
    if result != 0 {
        trap_SetPbClStatus(1);
    }
    (*g_arenaservers).punkbuster.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"cl_punkbuster")));
}

unsafe fn Punkbuster_ConfirmDisable(ui: &mut Ui, result: qboolean) {
    let g_arenaservers: *mut arenaservers_t = ui.menu::<arenaservers_t>();
    if result != 0 {
        trap_SetPbClStatus(0);
        UI_Message(ui, punkbuster_msg.as_ptr() as *mut *const c_char);
    }
    (*g_arenaservers).punkbuster.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"cl_punkbuster")));
}

/*
=================
ArenaServers_Event
=================
*/
unsafe fn ArenaServers_Event(ui: &mut Ui, ptr: *mut c_void, event: c_int) {
    let g_arenaservers: *mut arenaservers_t = ui.menu::<arenaservers_t>();
    let g = &mut *addr_of_mut!((*g_arenaservers));

    let id = (*(ptr as *mut menucommon_s)).id;
    if event != QM_ACTIVATED && id != ID_LIST {
        return;
    }

    match id {
        ID_MASTER => {
            let mut value = g.master.curvalue;
            if value >= 1 {
                value += 1;
            }
            trap_Cvar_SetValue(c"ui_browserMaster", value as f32);
            ArenaServers_SetType(ui, g_arenaservers, value);
        }

        ID_GAMETYPE => {
            trap_Cvar_SetValue(c"ui_browserGameType", g.gametype.curvalue as f32);
            ui.servers.g_gametype = g.gametype.curvalue;
            ArenaServers_UpdateMenu(ui, g_arenaservers);
        }

        ID_SORTKEY => {
            trap_Cvar_SetValue(c"ui_browserSortKey", g.sortkey.curvalue as f32);
            ArenaServers_Sort(ui, g_arenaservers, g.sortkey.curvalue);
            ArenaServers_UpdateMenu(ui, g_arenaservers);
        }

        ID_SHOW_FULL => {
            trap_Cvar_SetValue(c"ui_browserShowFull", g.showfull.curvalue as f32);
            ui.servers.g_fullservers = g.showfull.curvalue;
            ArenaServers_UpdateMenu(ui, g_arenaservers);
        }

        ID_SHOW_EMPTY => {
            trap_Cvar_SetValue(c"ui_browserShowEmpty", g.showempty.curvalue as f32);
            ui.servers.g_emptyservers = g.showempty.curvalue;
            ArenaServers_UpdateMenu(ui, g_arenaservers);
        }

        ID_LIST => {
            if event == QM_GOTFOCUS {
                ArenaServers_UpdatePicture(ui, g_arenaservers);
            }
        }

        ID_SCROLL_UP => {
            ScrollList_Key(ui, &mut g.list, K_UPARROW as c_int);
        }

        ID_SCROLL_DOWN => {
            ScrollList_Key(ui, &mut g.list, K_DOWNARROW as c_int);
        }

        ID_BACK => {
            ArenaServers_StopRefresh(ui, g_arenaservers);
            ArenaServers_SaveChanges(g_arenaservers);
            UI_PopMenu(ui);
        }

        ID_REFRESH => ArenaServers_StartRefresh(ui, g_arenaservers),

        ID_SPECIFY => UI_SpecifyServerMenu(ui),

        ID_CREATE => UI_StartServerMenu(ui, qtrue),

        ID_CONNECT => ArenaServers_Go(ui, g_arenaservers),

        ID_REMOVE => {
            ArenaServers_Remove(ui, g_arenaservers);
            ArenaServers_UpdateMenu(ui, g_arenaservers);
        }

        ID_PUNKBUSTER => {
            if g.punkbuster.curvalue != 0 {
                UI_ConfirmMenu_Style(
                    ui,
                    c!("Enable Punkbuster?"),
                    UI_CENTER | UI_INVERSE | UI_SMALLFONT,
                    None,
                    Some(Punkbuster_ConfirmEnable),
                );
            } else {
                UI_ConfirmMenu_Style(
                    ui,
                    c!("Disable Punkbuster?"),
                    UI_CENTER | UI_INVERSE | UI_SMALLFONT,
                    None,
                    Some(Punkbuster_ConfirmDisable),
                );
            }
        }
        _ => {}
    }
}

/*
=================
ArenaServers_MenuDraw
=================
*/
unsafe fn ArenaServers_MenuDraw(ui: &mut Ui) {
    let g_arenaservers: *mut arenaservers_t = ui.menu::<arenaservers_t>();
    if (*g_arenaservers).refreshservers != 0 {
        ArenaServers_DoRefresh(ui, g_arenaservers);
    }

    Menu_Draw(ui, addr_of_mut!((*g_arenaservers).menu));
}

/*
=================
ArenaServers_MenuKey
=================
*/
unsafe fn ArenaServers_MenuKey(ui: &mut Ui, key: c_int) -> sfxHandle_t {
    let g_arenaservers: *mut arenaservers_t = ui.menu::<arenaservers_t>();
    if key == K_SPACE as c_int && (*g_arenaservers).refreshservers != 0 {
        ArenaServers_StopRefresh(ui, g_arenaservers);
        return ui.qm.menu_move_sound;
    }

    if (key == K_DEL as c_int || key == K_KP_DEL as c_int)
        && ui.servers.g_servertype == AS_FAVORITES
        && Menu_ItemAtCursor(addr_of_mut!((*g_arenaservers).menu))
            == addr_of_mut!((*g_arenaservers).list) as *mut c_void
    {
        ArenaServers_Remove(ui, g_arenaservers);
        ArenaServers_UpdateMenu(ui, g_arenaservers);
        return ui.qm.menu_move_sound;
    }

    if key == K_MOUSE2 as c_int || key == K_ESCAPE as c_int {
        ArenaServers_StopRefresh(ui, g_arenaservers);
        ArenaServers_SaveChanges(g_arenaservers);
    }

    Menu_DefaultKey(ui, addr_of_mut!((*g_arenaservers).menu), key)
}

/// A spin control or radio button of the filters at the top.
fn ArenaServers_Filter(c: &mut menucommon_s, type_: c_int, name: *const c_char, id: c_int, y: c_int) {
    c.type_ = type_;
    c.name = name as *mut c_char;
    c.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    c.callback = Some(ArenaServers_Event);
    c.id = id;
    c.x = 320;
    c.y = y;
}

/// One of the buttons at the bottom.
fn ArenaServers_Button(
    b: &mut menubitmap_s,
    name: *const c_char,
    flags: c_uint,
    id: c_int,
    x: c_int,
    focuspic: *const c_char,
) {
    b.generic.type_ = MTYPE_BITMAP;
    b.generic.name = name as *mut c_char;
    b.generic.flags = flags;
    b.generic.callback = Some(ArenaServers_Event);
    b.generic.id = id;
    b.generic.x = x;
    b.generic.y = 480 - 64;
    b.width = 128;
    b.height = 64;
    b.focuspic = focuspic as *mut c_char;
}

/*
=================
ArenaServers_MenuInit
=================
*/
unsafe fn ArenaServers_MenuInit(ui: &mut Ui) -> Box<arenaservers_t> {
    // zero set all our globals
    let mut g_arenaservers_box: Box<arenaservers_t> = Box::<arenaservers_t>::new_zeroed().assume_init();
    let g_arenaservers: *mut arenaservers_t = &mut *g_arenaservers_box;
    let g = &mut *addr_of_mut!((*g_arenaservers));

    ArenaServers_Cache();

    g.menu.fullscreen = qtrue;
    g.menu.wrapAround = qtrue;
    g.menu.draw = Some(ArenaServers_MenuDraw);
    g.menu.key = Some(ArenaServers_MenuKey);

    g.banner.generic.type_ = MTYPE_BTEXT;
    g.banner.generic.flags = QMF_CENTER_JUSTIFY;
    g.banner.generic.x = 320;
    g.banner.generic.y = 16;
    g.banner.string = c!("ARENA SERVERS") as *mut c_char;
    g.banner.style = UI_CENTER;
    g.banner.color = color_white.as_ptr().cast_mut();

    let mut y = 80;
    ArenaServers_Filter(&mut g.master.generic, MTYPE_SPINCONTROL, c!("Servers:"), ID_MASTER, y);
    g.master.itemnames = master_items.as_ptr() as *mut *const c_char;

    y += SMALLCHAR_HEIGHT;
    ArenaServers_Filter(&mut g.gametype.generic, MTYPE_SPINCONTROL, c!("Game Type:"), ID_GAMETYPE, y);
    g.gametype.itemnames = servertype_items.as_ptr() as *mut *const c_char;

    y += SMALLCHAR_HEIGHT;
    ArenaServers_Filter(&mut g.sortkey.generic, MTYPE_SPINCONTROL, c!("Sort By:"), ID_SORTKEY, y);
    g.sortkey.itemnames = sortkey_items.as_ptr() as *mut *const c_char;

    y += SMALLCHAR_HEIGHT;
    ArenaServers_Filter(&mut g.showfull.generic, MTYPE_RADIOBUTTON, c!("Show Full:"), ID_SHOW_FULL, y);

    y += SMALLCHAR_HEIGHT;
    ArenaServers_Filter(&mut g.showempty.generic, MTYPE_RADIOBUTTON, c!("Show Empty:"), ID_SHOW_EMPTY, y);

    y += 3 * SMALLCHAR_HEIGHT;
    g.list.generic.type_ = MTYPE_SCROLLLIST;
    g.list.generic.flags = QMF_HIGHLIGHT_IF_FOCUS;
    g.list.generic.id = ID_LIST;
    g.list.generic.callback = Some(ArenaServers_Event);
    g.list.generic.x = 72;
    g.list.generic.y = y;
    g.list.width = MAX_LISTBOXWIDTH;
    g.list.height = 11;
    g.list.itemnames = g.items.as_mut_ptr() as *mut *const c_char;
    for i in 0..MAX_LISTBOXITEMS {
        g.items[i] = g.table[i].buff.as_mut_ptr();
    }

    g.mappic.generic.type_ = MTYPE_BITMAP;
    g.mappic.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    g.mappic.generic.x = 72;
    g.mappic.generic.y = 80;
    g.mappic.width = 128;
    g.mappic.height = 96;
    g.mappic.errorpic = ART_UNKNOWNMAP as *mut c_char;

    g.arrows.generic.type_ = MTYPE_BITMAP;
    g.arrows.generic.name = ART_ARROWS0 as *mut c_char;
    g.arrows.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    g.arrows.generic.callback = Some(ArenaServers_Event);
    g.arrows.generic.x = 512 + 48;
    g.arrows.generic.y = 240 - 64 + 16;
    g.arrows.width = 64;
    g.arrows.height = 128;

    g.up.generic.type_ = MTYPE_BITMAP;
    g.up.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_MOUSEONLY;
    g.up.generic.callback = Some(ArenaServers_Event);
    g.up.generic.id = ID_SCROLL_UP;
    g.up.generic.x = 512 + 48;
    g.up.generic.y = 240 - 64 + 16;
    g.up.width = 64;
    g.up.height = 64;
    g.up.focuspic = ART_ARROWS_UP as *mut c_char;

    g.down.generic.type_ = MTYPE_BITMAP;
    g.down.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_MOUSEONLY;
    g.down.generic.callback = Some(ArenaServers_Event);
    g.down.generic.id = ID_SCROLL_DOWN;
    g.down.generic.x = 512 + 48;
    g.down.generic.y = 240 + 16;
    g.down.width = 64;
    g.down.height = 64;
    g.down.focuspic = ART_ARROWS_DOWN as *mut c_char;

    y = 376;
    g.status.generic.type_ = MTYPE_TEXT;
    g.status.generic.x = 320;
    g.status.generic.y = y;
    g.status.string = g.statusbuffer.as_mut_ptr();
    g.status.style = UI_CENTER | UI_SMALLFONT;
    g.status.color = menu_text_color.as_ptr().cast_mut();

    y += SMALLCHAR_HEIGHT;
    g.statusbar.generic.type_ = MTYPE_TEXT;
    g.statusbar.generic.x = 320;
    g.statusbar.generic.y = y;
    g.statusbar.string = c!("") as *mut c_char;
    g.statusbar.style = UI_CENTER | UI_SMALLFONT;
    g.statusbar.color = text_color_normal.as_ptr().cast_mut();

    g.remove.generic.type_ = MTYPE_BITMAP;
    g.remove.generic.name = ART_REMOVE0 as *mut c_char;
    g.remove.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    g.remove.generic.callback = Some(ArenaServers_Event);
    g.remove.generic.id = ID_REMOVE;
    g.remove.generic.x = 450;
    g.remove.generic.y = 86;
    g.remove.width = 96;
    g.remove.height = 48;
    g.remove.focuspic = ART_REMOVE1 as *mut c_char;

    let lp = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    ArenaServers_Button(&mut g.back, ART_BACK0, lp, ID_BACK, 0, ART_BACK1);
    ArenaServers_Button(&mut g.specify, ART_SPECIFY0, lp, ID_SPECIFY, 128, ART_SPECIFY1);
    ArenaServers_Button(&mut g.refresh, ART_REFRESH0, lp, ID_REFRESH, 256, ART_REFRESH1);
    ArenaServers_Button(&mut g.create, ART_CREATE0, lp, ID_CREATE, 384, ART_CREATE1);
    ArenaServers_Button(&mut g.go, ART_CONNECT0, QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS, ID_CONNECT, 640, ART_CONNECT1);

    g.punkbuster.generic.type_ = MTYPE_SPINCONTROL;
    g.punkbuster.generic.name = c!("Punkbuster:") as *mut c_char;
    g.punkbuster.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    g.punkbuster.generic.callback = Some(ArenaServers_Event);
    g.punkbuster.generic.id = ID_PUNKBUSTER;
    g.punkbuster.generic.x = 480 + 32;
    g.punkbuster.generic.y = 144;
    g.punkbuster.itemnames = punkbuster_items.as_ptr() as *mut *const c_char;

    g.pblogo.generic.type_ = MTYPE_BITMAP;
    g.pblogo.generic.name = ART_PUNKBUSTER as *mut c_char;
    g.pblogo.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    g.pblogo.generic.x = 526;
    g.pblogo.generic.y = 176;
    g.pblogo.width = 32;
    g.pblogo.height = 16;
    g.pblogo.errorpic = ART_UNKNOWNMAP as *mut c_char;

    Menu_AddItem(&mut g.menu, addr_of_mut!(g.banner) as *mut c_void);

    Menu_AddItem(&mut g.menu, addr_of_mut!(g.master) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.gametype) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.sortkey) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.showfull) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.showempty) as *mut c_void);

    Menu_AddItem(&mut g.menu, addr_of_mut!(g.mappic) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.list) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.status) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.statusbar) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.arrows) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.up) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.down) as *mut c_void);

    Menu_AddItem(&mut g.menu, addr_of_mut!(g.remove) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.back) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.specify) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.refresh) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.create) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.go) as *mut c_void);

    Menu_AddItem(&mut g.menu, addr_of_mut!(g.punkbuster) as *mut c_void);
    Menu_AddItem(&mut g.menu, addr_of_mut!(g.pblogo) as *mut c_void);

    ArenaServers_LoadFavorites(ui, g_arenaservers);

    ui.servers.g_servertype = c_ftoi(Com_Clamp(0.0, 3.0, ui.cv.ui_browserMaster.integer as f32));
    // hack to get rid of MPlayer stuff
    let mut value = ui.servers.g_servertype;
    if value >= 1 {
        value -= 1;
    }
    g.master.curvalue = value;

    ui.servers.g_gametype = c_ftoi(Com_Clamp(0.0, 4.0, ui.cv.ui_browserGameType.integer as f32));
    g.gametype.curvalue = ui.servers.g_gametype;

    ui.servers.g_sortkey = c_ftoi(Com_Clamp(0.0, 4.0, ui.cv.ui_browserSortKey.integer as f32));
    g.sortkey.curvalue = ui.servers.g_sortkey;

    ui.servers.g_fullservers = c_ftoi(Com_Clamp(0.0, 1.0, ui.cv.ui_browserShowFull.integer as f32));
    g.showfull.curvalue = ui.servers.g_fullservers;

    ui.servers.g_emptyservers = c_ftoi(Com_Clamp(0.0, 1.0, ui.cv.ui_browserShowEmpty.integer as f32));
    g.showempty.curvalue = ui.servers.g_emptyservers;

    g.punkbuster.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"cl_punkbuster")));

    // force to initial state and refresh
    let type_ = ui.servers.g_servertype;
    ui.servers.g_servertype = -1;
    ArenaServers_SetType(ui, g_arenaservers, type_);

    trap_Cvar_Register(None, c"debug_protocol", c"", 0);

    g_arenaservers_box
}

/*
=================
ArenaServers_Cache
=================
*/
pub unsafe fn ArenaServers_Cache() {
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_BACK1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_CREATE0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_CREATE1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_SPECIFY0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_SPECIFY1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_REFRESH0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_REFRESH1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_CONNECT0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_CONNECT1));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ARROWS0));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ARROWS_UP));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_ARROWS_DOWN));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_UNKNOWNMAP));
    trap_R_RegisterShaderNoMip(cstr_ptr(ART_PUNKBUSTER));
}

/*
=================
UI_ArenaServersMenu
=================
*/
pub unsafe fn UI_ArenaServersMenu(ui: &mut Ui) {
    let g_arenaservers_box = ArenaServers_MenuInit(ui);
    UI_PushMenu(ui, Menu::from(g_arenaservers_box));
}
