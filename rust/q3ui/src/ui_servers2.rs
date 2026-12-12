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

const ART_BACK0: &CStr = c"menu/art/back_0";
const ART_BACK1: &CStr = c"menu/art/back_1";
const ART_CREATE0: &CStr = c"menu/art/create_0";
const ART_CREATE1: &CStr = c"menu/art/create_1";
const ART_SPECIFY0: &CStr = c"menu/art/specify_0";
const ART_SPECIFY1: &CStr = c"menu/art/specify_1";
const ART_REFRESH0: &CStr = c"menu/art/refresh_0";
const ART_REFRESH1: &CStr = c"menu/art/refresh_1";
const ART_CONNECT0: &CStr = c"menu/art/fight_0";
const ART_CONNECT1: &CStr = c"menu/art/fight_1";
const ART_ARROWS0: &CStr = c"menu/art/arrows_vert_0";
const ART_ARROWS_UP: &CStr = c"menu/art/arrows_vert_top";
const ART_ARROWS_DOWN: &CStr = c"menu/art/arrows_vert_bot";
const ART_UNKNOWNMAP: &CStr = c"menu/art/unknownmap";
const ART_REMOVE0: &CStr = c"menu/art/delete_0";
const ART_REMOVE1: &CStr = c"menu/art/delete_1";
const ART_PUNKBUSTER: &CStr = c"menu/art/pblogo";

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

static master_items: [&CStr; 3] = [c"Local", c"Internet", c"Favorites"];

static servertype_items: [&CStr; 5] = [c"All", c"Free For All", c"Team Deathmatch", c"Tournament", c"Capture the Flag"];

static sortkey_items: [&CStr; 5] =
    [c"Server Name", c"Map Name", c"Open Player Spots", c"Game Type", c"Ping Time"];

static gamenames: [&CStr; 13] = [
    c"DM ",            // deathmatch
    c"1v1",            // tournament
    c"SP ",            // single player
    c"Team DM",        // team deathmatch
    c"CTF",            // capture the flag
    c"One Flag CTF",   // one flag ctf
    c"OverLoad",       // Overload
    c"Harvester",      // Harvester
    c"Rocket Arena 3", // Rocket Arena 3
    c"Q3F",            // Q3F
    c"Urban Terror",   // Urban Terror
    c"OSP",            // Orange Smoothie Productions
    c"???",            // unknown
];

static netnames: [&CStr; 3] = [c"???", c"UDP", c"IPX"];

static quake3worldMessage: &CStr = c"Visit www.quake3world.com - News, Community, Events, Files";

pub static punkbuster_items: [&CStr; 2] = [c"Disabled", c"Enabled"];

pub static punkbuster_msg: [&CStr; 4] = [c"PunkBuster will be", c"disabled the next time", c"Quake III Arena", c"is started."];

#[repr(C)]
#[derive(Copy, Clone)]
struct pinglist_t {
    adrstr: [c_char; MAX_ADDRESSLENGTH as usize],
    start: c_int,
}
q3zero::zeroable!(pinglist_t);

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
q3zero::zeroable!(servernode_t);

#[repr(C)]
#[derive(Copy, Clone)]
struct table_t {
    buff: [c_char; MAX_LISTBOXWIDTH as usize],
    /// the row's server: ui.servers.lists[list].nodes[node]
    list: usize,
    node: usize,
}
q3zero::zeroable!(table_t);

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
q3zero::zeroable!(arenaservers_t);
menu_items! { arenaservers_t { banner: Text, master: List, gametype: List, sortkey: List, showfull: RadioButton, showempty: RadioButton, list: List, mappic: Bitmap, arrows: Bitmap, up: Bitmap, down: Bitmap, status: Text, statusbar: Text, remove: Bitmap, back: Bitmap, refresh: Bitmap, specify: Bitmap, create: Bitmap, go: Bitmap, punkbuster: List, pblogo: Bitmap }
    fn buf(&self, a: u16, _b: u16) -> CString {
        match a {
            0 => cstr(&self.statusbuffer),
            _ => cstr(&self.picname),
        }
    }
    fn name(&self, _a: u16, i: usize) -> CString {
        cstr(&self.table[i].buff)
    }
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
            let list = |n: usize| ServerList { nodes: (0..n).map(|_| q3zero::zeroed()).collect(), num: 0 };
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
/// `sortkey`: g_sortkey
fn ArenaServers_Compare(t1: &servernode_t, t2: &servernode_t, sortkey: c_int) -> c_int {
    match sortkey {
        SORT_HOST => return Q_stricmp(&cstr(&t1.hostname), &cstr(&t2.hostname)),

        SORT_MAP => return Q_stricmp(&cstr(&t1.mapname), &cstr(&t2.mapname)),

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
            return Q_stricmp(&cstr(&t1.hostname), &cstr(&t2.hostname));
        }
        _ => {}
    }

    0
}


/// `qsort( g_arenaservers.serverlist, *g_arenaservers.numservers, sizeof( servernode_t ), ArenaServers_Compare )`
/// (a stable sort: the C's qsort does not keep equal servers in order)
fn ArenaServers_qsort(ui: &mut Ui, g: &arenaservers_t) {
    let sortkey = ui.servers.g_sortkey;
    let list = &mut ui.servers.lists[g.shown];
    let num = list.num as usize;
    list.nodes[..num].sort_by(|a, b| ArenaServers_Compare(a, b, sortkey).cmp(&0));
}

/*
=================
ArenaServers_Go
=================
*/
fn ArenaServers_Go(ui: &mut Ui, g: &arenaservers_t) {
    // the C's NULL check was for a row the table never filled
    if g.list.curvalue < g.list.numitems {
        let row = &g.table[g.list.curvalue as usize];
        let servernode = &ui.servers.lists[row.list].nodes[row.node];
        trap_Cmd_ExecuteText(EXEC_APPEND as c_int, &va!(c"connect %s\n", cstr(&servernode.adrstr)));
    }
}

/*
=================
ArenaServers_UpdatePicture
=================
*/
fn ArenaServers_UpdatePicture(ui: &mut Ui, g: &mut arenaservers_t) {
    if g.list.numitems == 0 {
        g.mappic.generic.name = ItemStr::None;
    } else {
        let row = &g.table[g.list.curvalue as usize];
        let servernode = &ui.servers.lists[row.list].nodes[row.node];
        com_sprintf!(&mut g.picname, c"levelshots/%s.tga", cstr(&servernode.mapname));
        g.mappic.generic.name = ItemStr::Buf(1, 0);
    }

    // force shader update during draw
    g.mappic.shader = 0;
}

/*
=================
ArenaServers_UpdateMenu
=================
*/
fn ArenaServers_UpdateMenu(ui: &mut Ui, g: &mut arenaservers_t) {
    if g.numqueriedservers > 0 {
        // servers found
        if g.refreshservers != 0 && g.currentping <= g.numqueriedservers {
            // show progress
            com_sprintf!(&mut g.statusbuffer, c"%d of %d Arena Servers.", g.currentping, g.numqueriedservers);
            g.statusbar.string = ItemStr::Static(c"Press SPACE to stop");
            ArenaServers_qsort(ui, g);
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
                g.statusbar.string = ItemStr::Static(quake3worldMessage);
            } else {
                g.statusbar.string = ItemStr::Static(c"");
            }
        }
    } else {
        // no servers found
        if g.refreshservers != 0 {
            Q_strncpyz(&mut g.statusbuffer, c"Scanning For Servers.");
            g.statusbar.string = ItemStr::Static(c"Press SPACE to stop");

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
                Q_strncpyz(&mut g.statusbuffer, c"No Response From Master Server.");
            } else {
                Q_strncpyz(&mut g.statusbuffer, c"No Servers Found.");
            }

            // update status bar
            if ui.servers.g_servertype == AS_GLOBAL || ui.servers.g_servertype == AS_MPLAYER {
                g.statusbar.string = ItemStr::Static(quake3worldMessage);
            } else {
                g.statusbar.string = ItemStr::Static(c"");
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
        ArenaServers_UpdatePicture(ui, g);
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

            let pingColor: &[u8; 3] = if sn.pingtime < sn.minPing {
                S_COLOR_BLUE
            } else if sn.maxPing != 0 && sn.pingtime > sn.maxPing {
                S_COLOR_BLUE
            } else if sn.pingtime < 200 {
                S_COLOR_GREEN
            } else if sn.pingtime < 400 {
                S_COLOR_YELLOW
            } else {
                S_COLOR_RED
            };
            let pingColor = CStr::from_bytes_with_nul(pingColor).unwrap_or(c"");

            // (the C reads past netnames for a nettype the server made up)
            let nettype = netnames.get(sn.nettype as usize).copied().unwrap_or(c"???");

            com_sprintf!(
                &mut tableptr.buff,
                c"%-20.20s %-12.12s %2d/%2d %-8.8s %3s %s%3d ^3%s",
                cstr(&sn.hostname),
                cstr(&sn.mapname),
                sn.numclients,
                sn.maxclients,
                cstr(&sn.gamename),
                nettype,
                pingColor,
                sn.pingtime,
                if sn.bPB != 0 { c"Yes" } else { c"No" },
            );
            j += 1;
        }
        i += 1;
    }

    g.list.numitems = j;
    g.list.curvalue = 0;
    g.list.top = 0;

    // update picture
    ArenaServers_UpdatePicture(ui, g);
}

/*
=================
ArenaServers_Remove
=================
*/
fn ArenaServers_Remove(ui: &mut Ui, g: &mut arenaservers_t) {
    let mut i: c_int;

    if g.list.numitems == 0 {
        return;
    }

    // remove selected item from display list
    // items are in scattered order due to sort and cull
    // perform delete on list box contents, resync all lists
    let row = g.table[g.list.curvalue as usize];
    let adrstr = ui.servers.lists[row.list].nodes[row.node].adrstr;

    // find address in master list
    i = 0;
    while i < g.numfavoriteaddresses {
        if Q_stricmp(&cstr(&g.favoriteaddresses[i as usize]), &cstr(&adrstr)) == 0 {
            break;
        }
        i += 1;
    }

    // delete address from master list
    if i <= g.numfavoriteaddresses - 1 {
        if i < g.numfavoriteaddresses - 1 {
            // shift items up (the C's memcpy size is sizeof(MAX_ADDRESSLENGTH), an int)
            let flat = g.favoriteaddresses.as_flattened_mut();
            let at = i as usize * MAX_ADDRESSLENGTH as usize;
            let n = ((g.numfavoriteaddresses - i - 1) as usize).wrapping_mul(size_of::<c_int>());
            flat.copy_within(at + MAX_ADDRESSLENGTH as usize..at + MAX_ADDRESSLENGTH as usize + n, at);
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
            let num = ui.servers.lists[LIST_FAVORITE].num as usize;
            ui.servers.lists[LIST_FAVORITE].nodes.copy_within(i as usize + 1..num, i as usize);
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
fn ArenaServers_Insert(ui: &mut Ui, g: &mut arenaservers_t, adrstr: &CStr, info: &CStr, pingtime: c_int) {
    if pingtime >= ArenaServers_MaxPing() && ui.servers.g_servertype != AS_FAVORITES {
        // slow global or local servers do not get entered
        return;
    }

    let list = &mut ui.servers.lists[g.shown];
    let at: usize;
    if list.num >= g.maxservers {
        // list full;
        at = (list.num - 1) as usize;
    } else {
        // next slot
        at = list.num as usize;
        list.num += 1;
    }
    let sn = &mut list.nodes[at];

    Q_strncpyz(&mut sn.adrstr, adrstr);

    Q_strncpyz(&mut sn.hostname[..MAX_HOSTNAMELENGTH as usize], &Info_ValueForKey(info, c"hostname"));
    Q_CleanStr(&mut sn.hostname);
    Q_strupr(&mut sn.hostname);

    Q_strncpyz(&mut sn.mapname[..MAX_MAPNAMELENGTH as usize], &Info_ValueForKey(info, c"mapname"));
    Q_CleanStr(&mut sn.mapname);
    Q_strupr(&mut sn.mapname);

    sn.numclients = atoi(&Info_ValueForKey(info, c"clients"));
    sn.maxclients = atoi(&Info_ValueForKey(info, c"sv_maxclients"));
    sn.pingtime = pingtime;
    sn.minPing = atoi(&Info_ValueForKey(info, c"minPing"));
    sn.maxPing = atoi(&Info_ValueForKey(info, c"maxPing"));
    sn.bPB = atoi(&Info_ValueForKey(info, c"punkbuster")) as qboolean;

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
    sn.nettype = atoi(&Info_ValueForKey(info, c"nettype"));

    let s = Info_ValueForKey(info, c"game");
    let mut i = atoi(&Info_ValueForKey(info, c"gametype"));
    if i < 0 {
        i = 0;
    } else if i > 11 {
        i = 12;
    }
    if !s.is_empty() {
        sn.gametype = i; //-1;
        Q_strncpyz(&mut sn.gamename, &s);
    } else {
        sn.gametype = i;
        Q_strncpyz(&mut sn.gamename, gamenames[i as usize]);
    }
}

/*
=================
ArenaServers_InsertFavorites

Insert nonresponsive address book entries into display lists.
=================
*/
pub fn ArenaServers_InsertFavorites(ui: &mut Ui, g: &mut arenaservers_t) {
    let mut info: [c_char; MAX_INFO_STRING as usize] = [0; MAX_INFO_STRING as usize];

    // resync existing results with new or deleted cvars
    info[0] = 0;
    Info_SetValueForKey(&mut info, c"hostname", c"No Response");
    let mut i: c_int = 0;
    while i < g.numfavoriteaddresses {
        // find favorite address in refresh list
        let mut j: c_int = 0;
        while j < ui.servers.lists[LIST_FAVORITE].num {
            if Q_stricmp(
                &cstr(&g.favoriteaddresses[i as usize]),
                &cstr(&ui.servers.lists[LIST_FAVORITE].nodes[j as usize].adrstr),
            ) == 0
            {
                break;
            }
            j += 1;
        }

        if j >= ui.servers.lists[LIST_FAVORITE].num {
            // not in list, add it
            let adr = g.favoriteaddresses[i as usize];
            ArenaServers_Insert(ui, g, &cstr(&adr), &cstr(&info), ArenaServers_MaxPing());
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
pub fn ArenaServers_LoadFavorites(ui: &mut Ui, g: &mut arenaservers_t) {
    // (the C's emptyinfo is set and never read)
    let mut adrstr: [c_char; MAX_ADDRESSLENGTH as usize] = [0; MAX_ADDRESSLENGTH as usize];
    let mut found = qfalse;

    // copy the old
    let templist: Vec<servernode_t> = ui.servers.lists[LIST_FAVORITE].nodes.clone();
    let numtempitems = ui.servers.lists[LIST_FAVORITE].num;

    // clear the current for sync
    ui.servers.lists[LIST_FAVORITE].nodes.iter_mut().for_each(|n| *n = q3zero::zeroed());
    ui.servers.lists[LIST_FAVORITE].num = 0;

    // resync existing results with new or deleted cvars
    for i in 0..MAX_FAVORITESERVERS {
        trap_Cvar_VariableStringBuffer(&va!(c"server%d", i + 1), &mut adrstr);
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
        Q_strncpyz(&mut g.favoriteaddresses[ui.servers.lists[LIST_FAVORITE].num as usize], &cstr(&adrstr));

        // find this server in the old list
        let mut j: c_int = 0;
        while j < numtempitems {
            if Q_stricmp(&cstr(&templist[j as usize].adrstr), &cstr(&adrstr)) == 0 {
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
            Q_strncpyz(&mut fav.nodes[n].adrstr, &cstr(&adrstr));
            fav.nodes[n].pingtime = ArenaServers_MaxPing();
        }

        fav.num += 1;
    }

    g.numfavoriteaddresses = ui.servers.lists[LIST_FAVORITE].num;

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
fn ArenaServers_StopRefresh(ui: &mut Ui, g: &mut arenaservers_t) {
    if g.refreshservers == 0 {
        // not currently refreshing
        return;
    }

    g.refreshservers = qfalse;

    if ui.servers.g_servertype == AS_FAVORITES {
        // nonresponsive favorites must be shown
        ArenaServers_InsertFavorites(ui, g);
    }

    // final tally
    if g.numqueriedservers >= 0 {
        g.currentping = ui.servers.lists[g.shown].num;
        g.numqueriedservers = ui.servers.lists[g.shown].num;
    }

    // sort
    ArenaServers_qsort(ui, g);

    ArenaServers_UpdateMenu(ui, g);
}

/*
=================
ArenaServers_DoRefresh
=================
*/
fn ArenaServers_DoRefresh(ui: &mut Ui, g: &mut arenaservers_t) {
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
        trap_LAN_GetPing(i, &mut adrstr, &mut time);
        if adrstr[0] == 0 {
            // ignore empty or pending pings
            continue;
        }

        // find ping result in our local list
        let mut j: c_int = 0;
        while j < MAX_PINGREQUESTS {
            if Q_stricmp(&cstr(&adrstr), &cstr(&g.pinglist[j as usize].adrstr)) == 0 {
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
                trap_LAN_GetPingInfo(i, &mut info);
            }

            // insert ping results
            ArenaServers_Insert(ui, g, &cstr(&adrstr), &cstr(&info), time);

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
            Q_strncpyz(&mut adrstr, &cstr(&g.favoriteaddresses[g.currentping as usize]));
        } else {
            trap_LAN_GetServerAddressString(ui.servers.g_servertype, g.currentping, &mut adrstr);
        }

        Q_strncpyz(&mut g.pinglist[j as usize].adrstr, &cstr(&adrstr));
        g.pinglist[j as usize].start = ui.uis.realtime;

        trap_Cmd_ExecuteText(EXEC_NOW as c_int, &va!(c"ping %s\n", cstr(&adrstr)));

        // advance to next server
        g.currentping += 1;
        i += 1;
    }

    if trap_LAN_GetPingQueueCount() == 0 {
        // all pings completed
        ArenaServers_StopRefresh(ui, g);
        return;
    }

    // update the user interface with ping status
    ArenaServers_UpdateMenu(ui, g);
}

/*
=================
ArenaServers_StartRefresh
=================
*/
fn ArenaServers_StartRefresh(ui: &mut Ui, g: &mut arenaservers_t) {
    let i: c_int;
    let mut myargs: [c_char; 32] = [0; 32];
    let mut protocol: [c_char; 32] = [0; 32];

    // (the C clears maxservers * sizeof(table_t) bytes of the list: only
    // the nodes' fields a server fills are read, and Insert fills them all)
    ui.servers.lists[g.shown].nodes[..g.maxservers as usize].iter_mut().for_each(|n| *n = q3zero::zeroed());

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
    ArenaServers_UpdateMenu(ui, g);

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

        match g.gametype.curvalue {
            GAMES_FFA => {
                Q_strncpyz(&mut myargs, c" ffa");
            }

            GAMES_TEAMPLAY => {
                Q_strncpyz(&mut myargs, c" team");
            }

            GAMES_TOURNEY => {
                Q_strncpyz(&mut myargs, c" tourney");
            }

            GAMES_CTF => {
                Q_strncpyz(&mut myargs, c" ctf");
            }

            // GAMES_ALL and default
            _ => {
                myargs[0] = 0;
            }
        }

        if ui.servers.g_emptyservers != 0 {
            Q_strcat(&mut myargs, c" empty");
        }

        if ui.servers.g_fullservers != 0 {
            Q_strcat(&mut myargs, c" full");
        }

        protocol[0] = 0;
        trap_Cvar_VariableStringBuffer(c"debug_protocol", &mut protocol);
        if !cstr(&protocol).is_empty() {
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                &va!(c"globalservers %d %s%s\n", i, cstr(&protocol), cstr(&myargs)),
            );
        } else {
            trap_Cmd_ExecuteText(
                EXEC_APPEND as c_int,
                &va!(c"globalservers %d %d%s\n", i, c_ftoi(trap_Cvar_VariableValue(c"protocol")), cstr(&myargs)),
            );
        }
    }
}

/*
=================
ArenaServers_SaveChanges
=================
*/
pub fn ArenaServers_SaveChanges(g: &arenaservers_t) {
    let mut i: c_int = 0;
    while i < g.numfavoriteaddresses {
        trap_Cvar_Set(&va!(c"server%d", i + 1), &cstr(&g.favoriteaddresses[i as usize]));
        i += 1;
    }

    while i < MAX_FAVORITESERVERS {
        trap_Cvar_Set(&va!(c"server%d", i + 1), c"");
        i += 1;
    }
}

/*
=================
ArenaServers_Sort
=================
*/
pub fn ArenaServers_Sort(ui: &mut Ui, g: &arenaservers_t, type_: c_int) {
    if ui.servers.g_sortkey == type_ {
        return;
    }

    ui.servers.g_sortkey = type_;
    ArenaServers_qsort(ui, g);
}

/*
=================
ArenaServers_SetType
=================
*/
pub fn ArenaServers_SetType(ui: &mut Ui, g: &mut arenaservers_t, type_: c_int) {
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
        ArenaServers_StartRefresh(ui, g);
    } else {
        // avoid slow operation, use existing results
        g.currentping = ui.servers.lists[g.shown].num;
        g.numqueriedservers = ui.servers.lists[g.shown].num;
        ArenaServers_UpdateMenu(ui, g);
    }
    Q_strncpyz(&mut g.statusbuffer, c"hit refresh to update");
}

/*
=================
PunkBuster_Confirm
=================
*/
fn Punkbuster_ConfirmEnable(ui: &mut Ui, result: qboolean) {
    ui.with_menu::<arenaservers_t, _>(|_, g| {
        if result != 0 {
            trap_SetPbClStatus(1);
        }
        g.punkbuster.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"cl_punkbuster")));
    });
}

fn Punkbuster_ConfirmDisable(ui: &mut Ui, result: qboolean) {
    if result != 0 {
        trap_SetPbClStatus(0);
        UI_Message(ui, &punkbuster_msg);
    }
    ui.with_menu::<arenaservers_t, _>(|_, g| {
        g.punkbuster.curvalue = c_ftoi(Com_Clamp(0.0, 1.0, trap_Cvar_VariableValue(c"cl_punkbuster")));
    });
}

/*
=================
ArenaServers_Event
=================
*/
fn ArenaServers_Event(ui: &mut Ui, m: &mut dyn MenuItems, ptr: ItemId, event: c_int) {
    let id = m.common(ptr).id;
    if event != QM_ACTIVATED && id != ID_LIST {
        return;
    }

    let g = m.state::<arenaservers_t>();
    match id {
        ID_MASTER => {
            let mut value = g.master.curvalue;
            if value >= 1 {
                value += 1;
            }
            trap_Cvar_SetValue(c"ui_browserMaster", value as f32);
            ArenaServers_SetType(ui, g, value);
        }

        ID_GAMETYPE => {
            trap_Cvar_SetValue(c"ui_browserGameType", g.gametype.curvalue as f32);
            ui.servers.g_gametype = g.gametype.curvalue;
            ArenaServers_UpdateMenu(ui, g);
        }

        ID_SORTKEY => {
            trap_Cvar_SetValue(c"ui_browserSortKey", g.sortkey.curvalue as f32);
            ArenaServers_Sort(ui, g, g.sortkey.curvalue);
            ArenaServers_UpdateMenu(ui, g);
        }

        ID_SHOW_FULL => {
            trap_Cvar_SetValue(c"ui_browserShowFull", g.showfull.curvalue as f32);
            ui.servers.g_fullservers = g.showfull.curvalue;
            ArenaServers_UpdateMenu(ui, g);
        }

        ID_SHOW_EMPTY => {
            trap_Cvar_SetValue(c"ui_browserShowEmpty", g.showempty.curvalue as f32);
            ui.servers.g_emptyservers = g.showempty.curvalue;
            ArenaServers_UpdateMenu(ui, g);
        }

        ID_LIST => {
            if event == QM_GOTFOCUS {
                ArenaServers_UpdatePicture(ui, g);
            }
        }

        ID_SCROLL_UP => {
            ScrollList_Key(ui, m, arenaservers_t::list, K_UPARROW as c_int);
        }

        ID_SCROLL_DOWN => {
            ScrollList_Key(ui, m, arenaservers_t::list, K_DOWNARROW as c_int);
        }

        ID_BACK => {
            ArenaServers_StopRefresh(ui, g);
            ArenaServers_SaveChanges(g);
            UI_PopMenu(ui);
        }

        ID_REFRESH => ArenaServers_StartRefresh(ui, g),

        ID_SPECIFY => UI_SpecifyServerMenu(ui),

        ID_CREATE => UI_StartServerMenu(ui, qtrue),

        ID_CONNECT => ArenaServers_Go(ui, g),

        ID_REMOVE => {
            ArenaServers_Remove(ui, g);
            ArenaServers_UpdateMenu(ui, g);
        }

        ID_PUNKBUSTER => {
            if g.punkbuster.curvalue != 0 {
                UI_ConfirmMenu_Style(
                    ui,
                    c"Enable Punkbuster?",
                    UI_CENTER | UI_INVERSE | UI_SMALLFONT,
                    None,
                    Some(Punkbuster_ConfirmEnable),
                );
            } else {
                UI_ConfirmMenu_Style(
                    ui,
                    c"Disable Punkbuster?",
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
fn ArenaServers_MenuDraw(ui: &mut Ui, m: &mut dyn MenuItems) {
    let g = m.state::<arenaservers_t>();
    if g.refreshservers != 0 {
        ArenaServers_DoRefresh(ui, g);
    }

    Menu_Draw(ui, m);
}

/*
=================
ArenaServers_MenuKey
=================
*/
fn ArenaServers_MenuKey(ui: &mut Ui, m: &mut dyn MenuItems, key: c_int) -> sfxHandle_t {
    let g = m.state::<arenaservers_t>();
    if key == K_SPACE as c_int && g.refreshservers != 0 {
        ArenaServers_StopRefresh(ui, g);
        return ui.qm.menu_move_sound;
    }

    if (key == K_DEL as c_int || key == K_KP_DEL as c_int)
        && ui.servers.g_servertype == AS_FAVORITES
        && Menu_ItemAtCursor(&g.menu) == Some(arenaservers_t::list)
    {
        ArenaServers_Remove(ui, g);
        ArenaServers_UpdateMenu(ui, g);
        return ui.qm.menu_move_sound;
    }

    if key == K_MOUSE2 as c_int || key == K_ESCAPE as c_int {
        ArenaServers_StopRefresh(ui, g);
        ArenaServers_SaveChanges(g);
    }

    Menu_DefaultKey(ui, m, key)
}

/// A spin control or radio button of the filters at the top.
fn ArenaServers_Filter(c: &mut menucommon_s, type_: c_int, name: &'static CStr, id: c_int, y: c_int) {
    c.type_ = type_;
    c.name = ItemStr::Static(name);
    c.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    c.callback = Some(ArenaServers_Event);
    c.id = id;
    c.x = 320;
    c.y = y;
}

/// One of the buttons at the bottom.
fn ArenaServers_Button(
    b: &mut menubitmap_s,
    name: &'static CStr,
    flags: c_uint,
    id: c_int,
    x: c_int,
    focuspic: &'static CStr,
) {
    b.generic.type_ = MTYPE_BITMAP;
    b.generic.name = ItemStr::Static(name);
    b.generic.flags = flags;
    b.generic.callback = Some(ArenaServers_Event);
    b.generic.id = id;
    b.generic.x = x;
    b.generic.y = 480 - 64;
    b.width = 128;
    b.height = 64;
    b.focuspic = Some(focuspic);
}

/*
=================
ArenaServers_MenuInit
=================
*/
fn ArenaServers_MenuInit(ui: &mut Ui) -> Box<arenaservers_t> {
    // zero set all our globals
    let mut g_arenaservers_box: Box<arenaservers_t> = Box::new(q3zero::zeroed());
    let g = &mut *g_arenaservers_box;

    ArenaServers_Cache();

    g.menu.fullscreen = qtrue;
    g.menu.wrapAround = qtrue;
    g.menu.draw = Some(ArenaServers_MenuDraw);
    g.menu.key = Some(ArenaServers_MenuKey);

    g.banner.generic.type_ = MTYPE_BTEXT;
    g.banner.generic.flags = QMF_CENTER_JUSTIFY;
    g.banner.generic.x = 320;
    g.banner.generic.y = 16;
    g.banner.string = ItemStr::Static(c"ARENA SERVERS");
    g.banner.style = UI_CENTER;
    g.banner.color = Some(&color_white);

    let mut y = 80;
    ArenaServers_Filter(&mut g.master.generic, MTYPE_SPINCONTROL, c"Servers:", ID_MASTER, y);
    g.master.itemnames = ItemNames::Static(&master_items);

    y += SMALLCHAR_HEIGHT;
    ArenaServers_Filter(&mut g.gametype.generic, MTYPE_SPINCONTROL, c"Game Type:", ID_GAMETYPE, y);
    g.gametype.itemnames = ItemNames::Static(&servertype_items);

    y += SMALLCHAR_HEIGHT;
    ArenaServers_Filter(&mut g.sortkey.generic, MTYPE_SPINCONTROL, c"Sort By:", ID_SORTKEY, y);
    g.sortkey.itemnames = ItemNames::Static(&sortkey_items);

    y += SMALLCHAR_HEIGHT;
    ArenaServers_Filter(&mut g.showfull.generic, MTYPE_RADIOBUTTON, c"Show Full:", ID_SHOW_FULL, y);

    y += SMALLCHAR_HEIGHT;
    ArenaServers_Filter(&mut g.showempty.generic, MTYPE_RADIOBUTTON, c"Show Empty:", ID_SHOW_EMPTY, y);

    y += 3 * SMALLCHAR_HEIGHT;
    g.list.generic.type_ = MTYPE_SCROLLLIST;
    g.list.generic.flags = QMF_HIGHLIGHT_IF_FOCUS;
    g.list.generic.id = ID_LIST;
    g.list.generic.callback = Some(ArenaServers_Event);
    g.list.generic.x = 72;
    g.list.generic.y = y;
    g.list.width = MAX_LISTBOXWIDTH;
    g.list.height = 11;
    g.list.itemnames = ItemNames::Buf(0);

    g.mappic.generic.type_ = MTYPE_BITMAP;
    g.mappic.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    g.mappic.generic.x = 72;
    g.mappic.generic.y = 80;
    g.mappic.width = 128;
    g.mappic.height = 96;
    g.mappic.errorpic = Some(ART_UNKNOWNMAP);

    g.arrows.generic.type_ = MTYPE_BITMAP;
    g.arrows.generic.name = ItemStr::Static(ART_ARROWS0);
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
    g.up.focuspic = Some(ART_ARROWS_UP);

    g.down.generic.type_ = MTYPE_BITMAP;
    g.down.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS | QMF_MOUSEONLY;
    g.down.generic.callback = Some(ArenaServers_Event);
    g.down.generic.id = ID_SCROLL_DOWN;
    g.down.generic.x = 512 + 48;
    g.down.generic.y = 240 + 16;
    g.down.width = 64;
    g.down.height = 64;
    g.down.focuspic = Some(ART_ARROWS_DOWN);

    y = 376;
    g.status.generic.type_ = MTYPE_TEXT;
    g.status.generic.x = 320;
    g.status.generic.y = y;
    g.status.string = ItemStr::Buf(0, 0);
    g.status.style = UI_CENTER | UI_SMALLFONT;
    g.status.color = Some(&menu_text_color);

    y += SMALLCHAR_HEIGHT;
    g.statusbar.generic.type_ = MTYPE_TEXT;
    g.statusbar.generic.x = 320;
    g.statusbar.generic.y = y;
    g.statusbar.string = ItemStr::Static(c"");
    g.statusbar.style = UI_CENTER | UI_SMALLFONT;
    g.statusbar.color = Some(&text_color_normal);

    g.remove.generic.type_ = MTYPE_BITMAP;
    g.remove.generic.name = ItemStr::Static(ART_REMOVE0);
    g.remove.generic.flags = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    g.remove.generic.callback = Some(ArenaServers_Event);
    g.remove.generic.id = ID_REMOVE;
    g.remove.generic.x = 450;
    g.remove.generic.y = 86;
    g.remove.width = 96;
    g.remove.height = 48;
    g.remove.focuspic = Some(ART_REMOVE1);

    let lp = QMF_LEFT_JUSTIFY | QMF_PULSEIFFOCUS;
    ArenaServers_Button(&mut g.back, ART_BACK0, lp, ID_BACK, 0, ART_BACK1);
    ArenaServers_Button(&mut g.specify, ART_SPECIFY0, lp, ID_SPECIFY, 128, ART_SPECIFY1);
    ArenaServers_Button(&mut g.refresh, ART_REFRESH0, lp, ID_REFRESH, 256, ART_REFRESH1);
    ArenaServers_Button(&mut g.create, ART_CREATE0, lp, ID_CREATE, 384, ART_CREATE1);
    ArenaServers_Button(&mut g.go, ART_CONNECT0, QMF_RIGHT_JUSTIFY | QMF_PULSEIFFOCUS, ID_CONNECT, 640, ART_CONNECT1);

    g.punkbuster.generic.type_ = MTYPE_SPINCONTROL;
    g.punkbuster.generic.name = ItemStr::Static(c"Punkbuster:");
    g.punkbuster.generic.flags = QMF_PULSEIFFOCUS | QMF_SMALLFONT;
    g.punkbuster.generic.callback = Some(ArenaServers_Event);
    g.punkbuster.generic.id = ID_PUNKBUSTER;
    g.punkbuster.generic.x = 480 + 32;
    g.punkbuster.generic.y = 144;
    g.punkbuster.itemnames = ItemNames::Static(&punkbuster_items);

    g.pblogo.generic.type_ = MTYPE_BITMAP;
    g.pblogo.generic.name = ItemStr::Static(ART_PUNKBUSTER);
    g.pblogo.generic.flags = QMF_LEFT_JUSTIFY | QMF_INACTIVE;
    g.pblogo.generic.x = 526;
    g.pblogo.generic.y = 176;
    g.pblogo.width = 32;
    g.pblogo.height = 16;
    g.pblogo.errorpic = Some(ART_UNKNOWNMAP);

    Menu_AddItem(g, arenaservers_t::banner);

    Menu_AddItem(g, arenaservers_t::master);
    Menu_AddItem(g, arenaservers_t::gametype);
    Menu_AddItem(g, arenaservers_t::sortkey);
    Menu_AddItem(g, arenaservers_t::showfull);
    Menu_AddItem(g, arenaservers_t::showempty);

    Menu_AddItem(g, arenaservers_t::mappic);
    Menu_AddItem(g, arenaservers_t::list);
    Menu_AddItem(g, arenaservers_t::status);
    Menu_AddItem(g, arenaservers_t::statusbar);
    Menu_AddItem(g, arenaservers_t::arrows);
    Menu_AddItem(g, arenaservers_t::up);
    Menu_AddItem(g, arenaservers_t::down);

    Menu_AddItem(g, arenaservers_t::remove);
    Menu_AddItem(g, arenaservers_t::back);
    Menu_AddItem(g, arenaservers_t::specify);
    Menu_AddItem(g, arenaservers_t::refresh);
    Menu_AddItem(g, arenaservers_t::create);
    Menu_AddItem(g, arenaservers_t::go);

    Menu_AddItem(g, arenaservers_t::punkbuster);
    Menu_AddItem(g, arenaservers_t::pblogo);

    ArenaServers_LoadFavorites(ui, g);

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
    ArenaServers_SetType(ui, g, type_);

    trap_Cvar_Register(None, c"debug_protocol", c"", 0);

    g_arenaservers_box
}

/*
=================
ArenaServers_Cache
=================
*/
pub fn ArenaServers_Cache() {
    trap_R_RegisterShaderNoMip(ART_BACK0);
    trap_R_RegisterShaderNoMip(ART_BACK1);
    trap_R_RegisterShaderNoMip(ART_CREATE0);
    trap_R_RegisterShaderNoMip(ART_CREATE1);
    trap_R_RegisterShaderNoMip(ART_SPECIFY0);
    trap_R_RegisterShaderNoMip(ART_SPECIFY1);
    trap_R_RegisterShaderNoMip(ART_REFRESH0);
    trap_R_RegisterShaderNoMip(ART_REFRESH1);
    trap_R_RegisterShaderNoMip(ART_CONNECT0);
    trap_R_RegisterShaderNoMip(ART_CONNECT1);
    trap_R_RegisterShaderNoMip(ART_ARROWS0);
    trap_R_RegisterShaderNoMip(ART_ARROWS_UP);
    trap_R_RegisterShaderNoMip(ART_ARROWS_DOWN);
    trap_R_RegisterShaderNoMip(ART_UNKNOWNMAP);
    trap_R_RegisterShaderNoMip(ART_PUNKBUSTER);
}

/*
=================
UI_ArenaServersMenu
=================
*/
pub fn UI_ArenaServersMenu(ui: &mut Ui) {
    let g_arenaservers_box = ArenaServers_MenuInit(ui);
    UI_PushMenu(ui, Menu::from(g_arenaservers_box));
}
