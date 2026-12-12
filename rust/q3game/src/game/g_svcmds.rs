//! g_svcmds.c: the commands the server console can run but remote clients
//! cannot (ConsoleCommand), and the IP filter (addip, removeip, listip,
//! g_banIPs, g_filterBan) that ClientConnect asks through G_FilterPacket.
//!
//! Found in the C:
//! - StringToFilter copies a run of digits into num[128] without a bound,
//!   so a run of 128 or more digits (addip takes up to 1023 characters)
//!   overruns it. Here the digits past the 127th are skipped (consumed but
//!   not stored).
//! - G_FilterPacket fills m[] only up to the part of the address it gets
//!   to: for an address with fewer than four parts ("", "bot", "1.2") the
//!   rest of m[] is uninitialised and the filter compares garbage. Here
//!   m[] starts at 0.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later. The C it
//! replaces is Copyright (C) 1999-2005 Id Software, Inc.

// this file holds commands that can be executed by the server console, but not remote clients

use super::*;

/*
==============================================================================

PACKET FILTERING


You can add or remove addresses from the filter list with:

addip <ip>
removeip <ip>

The ip address is specified in dot format, and you can use '*' to match any value
so you can specify an entire class C network with "addip 192.246.40.*"

Removeip will only remove an address specified exactly the same way.  You cannot addip a subnet, then removeip a single host.

listip
Prints the current list of filters.

g_filterban <0 or 1>

If 1 (the default), then ip addresses matching the current list will be prohibited from entering the game.  This is the default setting.

If 0, then only addresses matching the list will be allowed.  This lets you easily set up a private game, or a game that only allows players from your local network.

TTimo NOTE: for persistence, bans are stored in g.cv.g_banIPs cvar MAX_CVAR_VALUE_STRING
The size of the cvar string buffer is limiting the banning to around 20 masks
this could be improved by putting some g_banIPs2 g_banIps3 etc. maybe
still, you should rely on PB for banning instead

==============================================================================
*/

#[repr(C)]
#[derive(Copy, Clone)]
pub struct ipFilter_t {
    pub mask: c_uint,
    pub compare: c_uint,
}

pub const MAX_IPFILTERS: c_int = 1024;

#[inline(always)]
fn is_digit(c: u8) -> bool {
    c.is_ascii_digit()
}

/*
=================
StringToFilter
=================
*/
fn StringToFilter(s: &CStr, f: &mut ipFilter_t) -> qboolean {
    let s = s.to_bytes();
    // the C's terminator: reads past the end see 0
    let at = |p: usize| -> u8 { s.get(p).copied().unwrap_or(0) };
    let mut p = 0usize;
    let mut num = [0 as c_char; 128];
    let mut i: usize;
    let mut j: usize;
    let mut b = [0 as byte; 4];
    let mut m = [0 as byte; 4];

    i = 0;
    while i < 4 {
        b[i] = 0;
        m[i] = 0;
        i += 1;
    }

    i = 0;
    while i < 4 {
        if at(p) < b'0' || at(p) > b'9' {
            if at(p) == b'*' {
                // 'match any'
                // b[i] and m[i] to 0
                p += 1;
                if at(p) == 0 {
                    break;
                }
                p += 1;
                i += 1;
                continue;
            }
            g_printf!(c"Bad filter address: %s\n", CString::new(&s[p.min(s.len())..]).unwrap());
            return qfalse;
        }

        j = 0;
        while is_digit(at(p)) {
            // the C has no bound here (see the module doc)
            if j < num.len() - 1 {
                num[j] = at(p) as c_char;
                j += 1;
            }
            p += 1;
        }
        num[j] = 0;
        b[i] = atoi(&cstr(&num)) as byte;
        m[i] = 255;

        if at(p) == 0 {
            break;
        }
        p += 1;
        i += 1;
    }

    f.mask = c_uint::from_ne_bytes(m);
    f.compare = c_uint::from_ne_bytes(b);

    qtrue
}

/*
=================
UpdateIPBans
=================
*/
fn UpdateIPBans(g: &mut Game) {
    let mut b: [byte; 4];
    let mut m: [byte; 4];
    let mut j: usize;
    let mut iplist_final = [0 as c_char; MAX_CVAR_VALUE_STRING as usize];
    let mut ip = [0 as c_char; 64];

    iplist_final[0] = 0;
    for f in &g.ipFilters {
        if f.compare == 0xffffffff {
            continue;
        }

        b = f.compare.to_ne_bytes();
        m = f.mask.to_ne_bytes();
        ip[0] = 0;
        j = 0;
        while j < 4 {
            if m[j] != 255 {
                Q_strcat(&mut ip, c"*");
            } else {
                Q_strcat(&mut ip, &va!(c"%i", b[j] as c_int));
            }
            Q_strcat(&mut ip, if j < 3 { c"." } else { c" " });
            j += 1;
        }
        if cstr(&iplist_final).to_bytes().len() + cstr(&ip).to_bytes().len() < MAX_CVAR_VALUE_STRING as usize {
            Q_strcat(&mut iplist_final, &cstr(&ip));
        } else {
            com_printf!(c"g_banIPs overflowed at MAX_CVAR_VALUE_STRING\n");
            break;
        }
    }

    trap_Cvar_Set(c"g_banIPs", &cstr(&iplist_final));
}

/*
=================
G_FilterPacket
=================
*/
pub fn G_FilterPacket(from: &CStr, g: &Game) -> qboolean {
    let from = from.to_bytes();
    let at = |p: usize| -> u8 { from.get(p).copied().unwrap_or(0) };
    let mut i: usize;
    let in_: c_uint;
    // uninitialised in the C (see the module doc)
    let mut m = [0 as byte; 4];
    let mut p: usize;

    i = 0;
    p = 0;
    while at(p) != 0 && i < 4 {
        m[i] = 0;
        while is_digit(at(p)) {
            m[i] = (m[i] as c_int * 10 + (at(p) as c_int - b'0' as c_int)) as byte;
            p += 1;
        }
        if at(p) == 0 || at(p) == b':' {
            break;
        }
        i += 1;
        p += 1;
    }

    in_ = c_uint::from_ne_bytes(m);

    for f in &g.ipFilters {
        if (in_ & f.mask) == f.compare {
            return (g.cv.g_filterBan.integer != 0) as qboolean;
        }
    }

    (g.cv.g_filterBan.integer == 0) as qboolean
}

/*
=================
AddIP
=================
*/
fn AddIP(str: &CStr, g: &mut Game) {
    // a free spot, else a new one
    let i = match g.ipFilters.iter().position(|f| f.compare == 0xffffffff) {
        Some(i) => i,
        None => {
            if g.ipFilters.len() == MAX_IPFILTERS as usize {
                g_printf!(c"IP filter list is full\n");
                return;
            }
            g.ipFilters.push(ipFilter_t { mask: 0, compare: 0 });
            g.ipFilters.len() - 1
        }
    };

    if StringToFilter(str, &mut g.ipFilters[i]) == 0 {
        g.ipFilters[i].compare = 0xffffffffu32;
    }

    UpdateIPBans(g);
}

/*
=================
G_ProcessIPBans
=================
*/
pub fn G_ProcessIPBans(g: &mut Game) {
    // the C splits g_banIPs.string in place (its copy `str` is unused)
    let list = cstr(&g.cv.g_banIPs.string).to_bytes().to_vec();
    let mut s = 0usize;
    let mut t = s;
    while t < list.len() {
        match list[s..].iter().position(|&c| c == b' ') {
            None => break,
            Some(k) => s += k,
        }
        let token_end = s;
        while s < list.len() && list[s] == b' ' {
            s += 1;
        }
        if token_end > t {
            AddIP(&CString::new(&list[t..token_end]).unwrap(), g);
        }
        t = s;
    }
}

/*
=================
Svcmd_AddIP_f
=================
*/
pub fn Svcmd_AddIP_f(g: &mut Game) {
    let mut str = [0 as c_char; MAX_TOKEN_CHARS as usize];

    if trap_Argc() < 2 {
        g_printf!(c"Usage:  addip <ip-mask>\n");
        return;
    }

    trap_Argv(1, &mut str);

    AddIP(&cstr(&str), g);
}

/*
=================
Svcmd_RemoveIP_f
=================
*/
pub fn Svcmd_RemoveIP_f(g: &mut Game) {
    let mut f = ipFilter_t { mask: 0, compare: 0 };
    let mut str = [0 as c_char; MAX_TOKEN_CHARS as usize];

    if trap_Argc() < 2 {
        g_printf!(c"Usage:  sv removeip <ip-mask>\n");
        return;
    }

    trap_Argv(1, &mut str);

    if StringToFilter(&cstr(&str), &mut f) == 0 {
        return;
    }

    if let Some(i) = g.ipFilters.iter().position(|x| x.mask == f.mask && x.compare == f.compare) {
        g.ipFilters[i].compare = 0xffffffffu32;
        g_printf!(c"Removed.\n");

        UpdateIPBans(g);
        return;
    }

    g_printf!(c"Didn't find %s.\n", str);
}

/*
===================
Svcmd_EntityList_f
===================
*/
pub fn Svcmd_EntityList_f(g: &mut Game) {
    let mut e: c_int;

    e = 1;
    while e < g.level.num_entities {
        let check = &g.ents[e as usize];
        if check.inuse == 0 {
            e += 1;
            continue;
        }
        g_printf!(c"%3i:", e);
        match check.s.eType {
            ET_GENERAL => g_printf!(c"ET_GENERAL          "),
            ET_PLAYER => g_printf!(c"ET_PLAYER           "),
            ET_ITEM => g_printf!(c"ET_ITEM             "),
            ET_MISSILE => g_printf!(c"ET_MISSILE          "),
            ET_MOVER => g_printf!(c"ET_MOVER            "),
            ET_BEAM => g_printf!(c"ET_BEAM             "),
            ET_PORTAL => g_printf!(c"ET_PORTAL           "),
            ET_SPEAKER => g_printf!(c"ET_SPEAKER          "),
            ET_PUSH_TRIGGER => g_printf!(c"ET_PUSH_TRIGGER     "),
            ET_TELEPORT_TRIGGER => g_printf!(c"ET_TELEPORT_TRIGGER "),
            ET_INVISIBLE => g_printf!(c"ET_INVISIBLE        "),
            ET_GRAPPLE => g_printf!(c"ET_GRAPPLE          "),
            _ => g_printf!(c"%3i                 ", check.s.eType),
        }

        if let Some(classname) = check.classname {
            g_printf!(c"%s", classname);
        }
        g_printf!(c"\n");
        e += 1;
    }
}

pub fn ClientForString(s: &CStr, g: &Game) -> Option<usize> {
    let mut i: c_int;
    let idnum: c_int;

    // numeric values are just slot numbers
    if is_digit(s.to_bytes().first().copied().unwrap_or(0)) {
        idnum = atoi(s);
        if idnum < 0 || idnum >= g.level.maxclients {
            com_printf!(c"Bad client slot: %i\n", idnum);
            return None;
        }

        let cl = &g.clients[idnum as usize];
        if cl.pers.connected == CON_DISCONNECTED {
            g_printf!(c"Client %i is not connected\n", idnum);
            return None;
        }
        return Some(idnum as usize);
    }

    // check for a name match
    i = 0;
    while i < g.level.maxclients {
        let cl = &g.clients[i as usize];
        if cl.pers.connected == CON_DISCONNECTED {
            i += 1;
            continue;
        }
        if Q_stricmp(&cstr(&cl.pers.netname), s) == 0 {
            return Some(i as usize);
        }
        i += 1;
    }

    g_printf!(c"User %s is not on the server\n", s);

    None
}

/*
===================
Svcmd_ForceTeam_f

forceteam <player> <team>
===================
*/
pub fn Svcmd_ForceTeam_f(g: &mut Game) {
    let mut str = [0 as c_char; MAX_TOKEN_CHARS as usize];

    // find the player
    trap_Argv(1, &mut str);
    let Some(cl) = ClientForString(&cstr(&str), g) else {
        return;
    };

    // set the team
    trap_Argv(2, &mut str);
    SetTeam(cl, &cstr(&str), g);
}

/*
=================
ConsoleCommand

=================
*/
pub fn ConsoleCommand(g: &mut Game) -> qboolean {
    let mut cmd = [0 as c_char; MAX_TOKEN_CHARS as usize];

    trap_Argv(0, &mut cmd);
    let cmd = cstr(&cmd);

    if Q_stricmp(&cmd, c"entitylist") == 0 {
        Svcmd_EntityList_f(g);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"forceteam") == 0 {
        Svcmd_ForceTeam_f(g);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"game_memory") == 0 {
        Svcmd_GameMem_f(g);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"addbot") == 0 {
        Svcmd_AddBot_f(g);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"botlist") == 0 {
        Svcmd_BotList_f(g);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"abort_podium") == 0 {
        Svcmd_AbortPodium_f(g);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"addip") == 0 {
        Svcmd_AddIP_f(g);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"removeip") == 0 {
        Svcmd_RemoveIP_f(g);
        return qtrue;
    }

    if Q_stricmp(&cmd, c"listip") == 0 {
        trap_SendConsoleCommand(EXEC_NOW as c_int, c"g_banIPs\n");
        return qtrue;
    }

    if g.cv.g_dedicated.integer != 0 {
        if Q_stricmp(&cmd, c"say") == 0 {
            trap_SendServerCommand(-1, &va!(c"print \"server: %s\"", ConcatArgs(1)));
            return qtrue;
        }
        // everything else will also be printed as a say command
        trap_SendServerCommand(-1, &va!(c"print \"server: %s\"", ConcatArgs(0)));
        return qtrue;
    }

    qfalse
}
