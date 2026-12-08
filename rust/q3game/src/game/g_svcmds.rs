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

extern "C" {
    // g_cmds.c, declared here as the C does
    fn ConcatArgs(start: c_int) -> *mut c_char;
}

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

TTimo NOTE: for persistence, bans are stored in g_banIPs cvar MAX_CVAR_VALUE_STRING
The size of the cvar string buffer is limiting the banning to around 20 masks
this could be improved by putting some g_banIPs2 g_banIps3 etc. maybe
still, you should rely on PB for banning instead

==============================================================================
*/

#[repr(C)]
#[derive(Copy, Clone)]
struct ipFilter_t {
    mask: c_uint,
    compare: c_uint,
}

const MAX_IPFILTERS: c_int = 1024;

static mut ipFilters: [ipFilter_t; MAX_IPFILTERS as usize] = [ipFilter_t { mask: 0, compare: 0 }; MAX_IPFILTERS as usize];
static mut numIPFilters: c_int = 0;

#[inline(always)]
unsafe fn is_digit(c: c_char) -> bool {
    c >= b'0' as c_char && c <= b'9' as c_char
}

/*
=================
StringToFilter
=================
*/
unsafe fn StringToFilter(mut s: *mut c_char, f: *mut ipFilter_t) -> qboolean {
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
        if *s < b'0' as c_char || *s > b'9' as c_char {
            if *s == b'*' as c_char {
                // 'match any'
                // b[i] and m[i] to 0
                s = s.add(1);
                if *s == 0 {
                    break;
                }
                s = s.add(1);
                i += 1;
                continue;
            }
            G_Printf(c!("Bad filter address: %s\n"), s);
            return qfalse;
        }

        j = 0;
        while is_digit(*s) {
            // the C has no bound here (see the module doc)
            if j < num.len() - 1 {
                num[j] = *s;
                j += 1;
            }
            s = s.add(1);
        }
        num[j] = 0;
        b[i] = atoi(num.as_ptr()) as byte;
        m[i] = 255;

        if *s == 0 {
            break;
        }
        s = s.add(1);
        i += 1;
    }

    (*f).mask = c_uint::from_ne_bytes(m);
    (*f).compare = c_uint::from_ne_bytes(b);

    qtrue
}

/*
=================
UpdateIPBans
=================
*/
unsafe fn UpdateIPBans() {
    let mut b: [byte; 4];
    let mut m: [byte; 4];
    let mut i: c_int;
    let mut j: usize;
    let mut iplist_final = [0 as c_char; MAX_CVAR_VALUE_STRING as usize];
    let mut ip = [0 as c_char; 64];

    iplist_final[0] = 0;
    i = 0;
    while i < numIPFilters {
        if ipFilters[i as usize].compare == 0xffffffff {
            i += 1;
            continue;
        }

        b = ipFilters[i as usize].compare.to_ne_bytes();
        m = ipFilters[i as usize].mask.to_ne_bytes();
        ip[0] = 0;
        j = 0;
        while j < 4 {
            if m[j] != 255 {
                Q_strcat(ip.as_mut_ptr(), ip.len() as c_int, c!("*"));
            } else {
                Q_strcat(ip.as_mut_ptr(), ip.len() as c_int, va(c!("%i"), b[j] as c_int));
            }
            Q_strcat(ip.as_mut_ptr(), ip.len() as c_int, if j < 3 { c!(".") } else { c!(" ") });
            j += 1;
        }
        if strlen(iplist_final.as_ptr()) + strlen(ip.as_ptr()) < MAX_CVAR_VALUE_STRING as usize {
            Q_strcat(iplist_final.as_mut_ptr(), iplist_final.len() as c_int, ip.as_ptr());
        } else {
            Com_Printf(c!("g_banIPs overflowed at MAX_CVAR_VALUE_STRING\n"));
            break;
        }
        i += 1;
    }

    trap_Cvar_Set(c!("g_banIPs"), iplist_final.as_ptr());
}

/*
=================
G_FilterPacket
=================
*/
#[no_mangle]
pub unsafe extern "C" fn G_FilterPacket(from: *mut c_char) -> qboolean {
    let mut i: usize;
    let in_: c_uint;
    // uninitialised in the C (see the module doc)
    let mut m = [0 as byte; 4];
    let mut p: *mut c_char;

    i = 0;
    p = from;
    while *p != 0 && i < 4 {
        m[i] = 0;
        while is_digit(*p) {
            m[i] = (m[i] as c_int * 10 + (*p as c_int - b'0' as c_int)) as byte;
            p = p.add(1);
        }
        if *p == 0 || *p == b':' as c_char {
            break;
        }
        i += 1;
        p = p.add(1);
    }

    in_ = c_uint::from_ne_bytes(m);

    i = 0;
    while i < numIPFilters as usize {
        if (in_ & ipFilters[i].mask) == ipFilters[i].compare {
            return (g_filterBan.integer != 0) as qboolean;
        }
        i += 1;
    }

    (g_filterBan.integer == 0) as qboolean
}

/*
=================
AddIP
=================
*/
unsafe fn AddIP(str: *mut c_char) {
    let mut i: c_int;

    i = 0;
    while i < numIPFilters {
        if ipFilters[i as usize].compare == 0xffffffff {
            break; // free spot
        }
        i += 1;
    }
    if i == numIPFilters {
        if numIPFilters == MAX_IPFILTERS {
            G_Printf(c!("IP filter list is full\n"));
            return;
        }
        numIPFilters += 1;
    }

    if StringToFilter(str, addr_of_mut!(ipFilters[i as usize])) == 0 {
        ipFilters[i as usize].compare = 0xffffffffu32;
    }

    UpdateIPBans();
}

/*
=================
G_ProcessIPBans
=================
*/
#[no_mangle]
pub unsafe extern "C" fn G_ProcessIPBans() {
    let mut s: *mut c_char;
    let mut t: *mut c_char;
    let mut str = [0 as c_char; MAX_CVAR_VALUE_STRING as usize];

    Q_strncpyz(str.as_mut_ptr(), g_banIPs.string.as_ptr(), str.len() as c_int);

    s = g_banIPs.string.as_mut_ptr();
    t = s;
    while *t != 0 {
        s = strchr(s, b' ' as c_int);
        if s.is_null() {
            break;
        }
        while *s == b' ' as c_char {
            *s = 0;
            s = s.add(1);
        }
        if *t != 0 {
            AddIP(t);
        }
        t = s;
    }
}

/*
=================
Svcmd_AddIP_f
=================
*/
#[no_mangle]
pub unsafe extern "C" fn Svcmd_AddIP_f() {
    let mut str = [0 as c_char; MAX_TOKEN_CHARS as usize];

    if trap_Argc() < 2 {
        G_Printf(c!("Usage:  addip <ip-mask>\n"));
        return;
    }

    trap_Argv(1, str.as_mut_ptr(), str.len() as c_int);

    AddIP(str.as_mut_ptr());
}

/*
=================
Svcmd_RemoveIP_f
=================
*/
#[no_mangle]
pub unsafe extern "C" fn Svcmd_RemoveIP_f() {
    let mut f = ipFilter_t { mask: 0, compare: 0 };
    let mut i: c_int;
    let mut str = [0 as c_char; MAX_TOKEN_CHARS as usize];

    if trap_Argc() < 2 {
        G_Printf(c!("Usage:  sv removeip <ip-mask>\n"));
        return;
    }

    trap_Argv(1, str.as_mut_ptr(), str.len() as c_int);

    if StringToFilter(str.as_mut_ptr(), &mut f) == 0 {
        return;
    }

    i = 0;
    while i < numIPFilters {
        if ipFilters[i as usize].mask == f.mask && ipFilters[i as usize].compare == f.compare {
            ipFilters[i as usize].compare = 0xffffffffu32;
            G_Printf(c!("Removed.\n"));

            UpdateIPBans();
            return;
        }
        i += 1;
    }

    G_Printf(c!("Didn't find %s.\n"), str.as_ptr());
}

/*
===================
Svcmd_EntityList_f
===================
*/
#[no_mangle]
pub unsafe extern "C" fn Svcmd_EntityList_f() {
    let mut e: c_int;
    let mut check: *mut gentity_t;

    check = (addr_of_mut!(g_entities) as *mut gentity_t).add(1);
    e = 1;
    while e < level.num_entities {
        if (*check).inuse == 0 {
            e += 1;
            check = check.add(1);
            continue;
        }
        G_Printf(c!("%3i:"), e);
        match (*check).s.eType {
            ET_GENERAL => G_Printf(c!("ET_GENERAL          ")),
            ET_PLAYER => G_Printf(c!("ET_PLAYER           ")),
            ET_ITEM => G_Printf(c!("ET_ITEM             ")),
            ET_MISSILE => G_Printf(c!("ET_MISSILE          ")),
            ET_MOVER => G_Printf(c!("ET_MOVER            ")),
            ET_BEAM => G_Printf(c!("ET_BEAM             ")),
            ET_PORTAL => G_Printf(c!("ET_PORTAL           ")),
            ET_SPEAKER => G_Printf(c!("ET_SPEAKER          ")),
            ET_PUSH_TRIGGER => G_Printf(c!("ET_PUSH_TRIGGER     ")),
            ET_TELEPORT_TRIGGER => G_Printf(c!("ET_TELEPORT_TRIGGER ")),
            ET_INVISIBLE => G_Printf(c!("ET_INVISIBLE        ")),
            ET_GRAPPLE => G_Printf(c!("ET_GRAPPLE          ")),
            _ => G_Printf(c!("%3i                 "), (*check).s.eType),
        }

        if !(*check).classname.is_null() {
            G_Printf(c!("%s"), (*check).classname);
        }
        G_Printf(c!("\n"));
        e += 1;
        check = check.add(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn ClientForString(s: *const c_char) -> *mut gclient_t {
    let mut cl: *mut gclient_t;
    let mut i: c_int;
    let idnum: c_int;

    // numeric values are just slot numbers
    if is_digit(*s) {
        idnum = atoi(s);
        if idnum < 0 || idnum >= level.maxclients {
            Com_Printf(c!("Bad client slot: %i\n"), idnum);
            return null_mut();
        }

        cl = level.clients.offset(idnum as isize);
        if (*cl).pers.connected == CON_DISCONNECTED {
            G_Printf(c!("Client %i is not connected\n"), idnum);
            return null_mut();
        }
        return cl;
    }

    // check for a name match
    i = 0;
    while i < level.maxclients {
        cl = level.clients.offset(i as isize);
        if (*cl).pers.connected == CON_DISCONNECTED {
            i += 1;
            continue;
        }
        if Q_stricmp((*cl).pers.netname.as_ptr(), s) == 0 {
            return cl;
        }
        i += 1;
    }

    G_Printf(c!("User %s is not on the server\n"), s);

    null_mut()
}

/*
===================
Svcmd_ForceTeam_f

forceteam <player> <team>
===================
*/
#[no_mangle]
pub unsafe extern "C" fn Svcmd_ForceTeam_f() {
    let cl: *mut gclient_t;
    let mut str = [0 as c_char; MAX_TOKEN_CHARS as usize];

    // find the player
    trap_Argv(1, str.as_mut_ptr(), str.len() as c_int);
    cl = ClientForString(str.as_ptr());
    if cl.is_null() {
        return;
    }

    // set the team
    trap_Argv(2, str.as_mut_ptr(), str.len() as c_int);
    SetTeam(
        (addr_of_mut!(g_entities) as *mut gentity_t).offset(cl.offset_from(level.clients)),
        str.as_mut_ptr(),
    );
}

/*
=================
ConsoleCommand

=================
*/
#[no_mangle]
pub unsafe extern "C" fn ConsoleCommand() -> qboolean {
    let mut cmd = [0 as c_char; MAX_TOKEN_CHARS as usize];

    trap_Argv(0, cmd.as_mut_ptr(), cmd.len() as c_int);

    if Q_stricmp(cmd.as_ptr(), c!("entitylist")) == 0 {
        Svcmd_EntityList_f();
        return qtrue;
    }

    if Q_stricmp(cmd.as_ptr(), c!("forceteam")) == 0 {
        Svcmd_ForceTeam_f();
        return qtrue;
    }

    if Q_stricmp(cmd.as_ptr(), c!("game_memory")) == 0 {
        Svcmd_GameMem_f();
        return qtrue;
    }

    if Q_stricmp(cmd.as_ptr(), c!("addbot")) == 0 {
        Svcmd_AddBot_f();
        return qtrue;
    }

    if Q_stricmp(cmd.as_ptr(), c!("botlist")) == 0 {
        Svcmd_BotList_f();
        return qtrue;
    }

    if Q_stricmp(cmd.as_ptr(), c!("abort_podium")) == 0 {
        Svcmd_AbortPodium_f();
        return qtrue;
    }

    if Q_stricmp(cmd.as_ptr(), c!("addip")) == 0 {
        Svcmd_AddIP_f();
        return qtrue;
    }

    if Q_stricmp(cmd.as_ptr(), c!("removeip")) == 0 {
        Svcmd_RemoveIP_f();
        return qtrue;
    }

    if Q_stricmp(cmd.as_ptr(), c!("listip")) == 0 {
        trap_SendConsoleCommand(EXEC_NOW, c!("g_banIPs\n"));
        return qtrue;
    }

    if g_dedicated.integer != 0 {
        if Q_stricmp(cmd.as_ptr(), c!("say")) == 0 {
            trap_SendServerCommand(-1, va(c!("print \"server: %s\""), ConcatArgs(1)));
            return qtrue;
        }
        // everything else will also be printed as a say command
        trap_SendServerCommand(-1, va(c!("print \"server: %s\""), ConcatArgs(0)));
        return qtrue;
    }

    qfalse
}
