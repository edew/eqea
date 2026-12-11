//! cl_ui.c: the client's side of the user interface module (ui): the
//! server browser lists (LAN_*), the cached server list, the key catcher,
//! the cd key, ui load/unload and the ui's system call table.
//!
//! Ported line for line. CL_UISystemCalls keeps the C's trap numbering and
//! argument handling: pointers through the calling Vm's accessors, floats as the int bits in
//! the low 32 bits of the intptr_t (VMF), float results returned as their
//! bits (FloatAsInt). sin, cos and atan2 compute in double, as the C calls
//! them, and narrow to float; floor, ceil and sqrt as gcc compiles them,
//! narrowed to float (see cl_cgame.rs: a NaN comes back untouched).
//!
//! Found in the C (bounds the port stops at, or where it pins down what
//! the C leaves to the compiler):
//! - CLUI_GetCDKey ignores buflen and always writes 17 bytes (16 key bytes
//!   and buf[16] = 0). The port does the same for buflen >= 17 (the ui
//!   passes 17); for a smaller buflen it writes a terminated key cut to
//!   buflen (nothing for buflen <= 0).
//! - CLUI_SetCDKey copies 16 bytes from the module's buffer whatever the
//!   string's length (reading past a shorter string, inside the module's
//!   memory). Kept.
//! - The trap pointers and lengths come from the module unchecked: the C
//!   masks the start of a bytecode module's pointer into its data segment,
//!   then reads or writes as many bytes as the call says, past the
//!   segment's end if the module asks. The port stops at the end, as in
//!   cl_cgame.rs: UI_MEMSET/MEMCPY/STRNCPY, UI_FS_READ/WRITE, the structs
//!   written (glconfig, the client state, font, tag, vmCvar_t ...), the cd
//!   key read (16 bytes), the poly read and C strings that cross it are
//!   ERR_DROP; the (buffer, size) outputs (UI_ARGV, the cvar, key, LAN,
//!   clipboard, configstring and cd key buffers) are cut to what fits.
//! - CL_InitUI converts Cvar_VariableValue("vm_ui") (a float) to the
//!   vmInterpret_t enum (unsigned): negative or huge values are undefined;
//!   the port converts as x86-64 does (c_ftou).
//! - LAN_AddServer and LAN_RemoveServer leave `count` NULL for an unknown
//!   source, but only dereference it when `servers` is set: no fault.
//! - FloatAsInt type-puns through a pointer (an aliasing violation); the
//!   port takes the float's bits.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use crate::cl_main::{client, Client, CLIENT};
use q3shared::com_err;
use q3shared::error::ComResult;
use std::ffi::{c_char, c_int, c_long, c_void};
use std::mem::{size_of, size_of_val};
use std::sync::atomic::Ordering::Relaxed;

use crate::cl_cgame::{ceil_as_gcc, floor_as_gcc, pc_source_file_and_line, CL_GetGlconfig};
use crate::cl_cin::{CIN_DrawCinematic, CIN_PlayCinematic, CIN_RunCinematic, CIN_SetExtents, CIN_StopCinematic};
use crate::cl_keys::{
    Key_ClearStates, Key_GetBinding, Key_GetOverstrikeMode, Key_IsDown, Key_KeynumToString, Key_SetBinding,
    Key_SetOverstrikeMode,
};
use crate::cl_main::{
    clear_ping, get_ping_info, get_ping_queue_count, server_status, CL_CDKeyValidate, CL_GetPing,
    CL_UpdateVisiblePings_f,
};
use crate::cl_scrn::SCR_UpdateScreen;
use crate::shared::*;
use crate::snd_dma::{S_RegisterSound, S_StartBackgroundTrack, S_StartLocalSound, S_StopBackgroundTrack};
use q3shared::modules::{ptr, UiExports, UiImports};
use qcommon::host::ModuleImports;
use qcommon::vm::{ui_exports, vm_call, vm_call_native, vm_create, vm_free, SyscallArgs, Vm};
use std::ffi::CStr;
use std::ptr::null_mut;

/*
====================
GetClientState
====================
*/
pub unsafe fn GetClientState(state: *mut uiClientState_t) {
    get_client_state(CLIENT.get(), state)
}

pub unsafe fn get_client_state(ctx: &mut Client, state: *mut uiClientState_t) {
    (*state).connectPacketCount = ctx.clc.connectPacketCount;
    (*state).connState = ctx.cls.state;
    Q_strncpyz(
        (*state).servername.as_mut_ptr(),
        ctx.cls.servername.as_ptr(),
        size_of_val(&(*state).servername) as c_int,
    );
    Q_strncpyz(
        (*state).updateInfoString.as_mut_ptr(),
        ctx.cls.updateInfoString.as_ptr(),
        size_of_val(&(*state).updateInfoString) as c_int,
    );
    Q_strncpyz(
        (*state).messageString.as_mut_ptr(),
        ctx.clc.serverMessage.as_ptr(),
        size_of_val(&(*state).messageString) as c_int,
    );
    (*state).clientNum = ctx.cl.snap.ps.clientNum;
}

/*
====================
LAN_LoadCachedServers
====================
*/
pub unsafe fn LAN_LoadCachedServers() -> ComResult<()> {
    lan_load_cached_servers(CLIENT.get())
}

pub unsafe fn lan_load_cached_servers(ctx: &mut Client) -> ComResult<()> {
    let mut size: c_int = 0;
    let mut fileIn: fileHandle_t = 0;
    ctx.cls.numfavoriteservers = 0;
    ctx.cls.nummplayerservers = 0;
    ctx.cls.numglobalservers = 0;
    ctx.cls.numGlobalServerAddresses = 0;
    if FS_SV_FOpenFileRead(c!("servercache.dat"), &mut fileIn)? != 0 {
        FS_Read(addr_of_mut!(ctx.cls.numglobalservers) as *mut c_void, size_of::<c_int>() as c_int, fileIn)?;
        FS_Read(addr_of_mut!(ctx.cls.nummplayerservers) as *mut c_void, size_of::<c_int>() as c_int, fileIn)?;
        FS_Read(addr_of_mut!(ctx.cls.numfavoriteservers) as *mut c_void, size_of::<c_int>() as c_int, fileIn)?;
        FS_Read(addr_of_mut!(size) as *mut c_void, size_of::<c_int>() as c_int, fileIn)?;
        if size as usize
            == size_of_val(&ctx.cls.globalServers)
                + size_of_val(&ctx.cls.favoriteServers)
                + size_of_val(&ctx.cls.mplayerServers)
        {
            FS_Read(
                addr_of_mut!(ctx.cls.globalServers) as *mut c_void,
                size_of_val(&ctx.cls.globalServers) as c_int,
                fileIn,
            )?;
            FS_Read(
                addr_of_mut!(ctx.cls.mplayerServers) as *mut c_void,
                size_of_val(&ctx.cls.mplayerServers) as c_int,
                fileIn,
            )?;
            FS_Read(
                addr_of_mut!(ctx.cls.favoriteServers) as *mut c_void,
                size_of_val(&ctx.cls.favoriteServers) as c_int,
                fileIn,
            )?;
        } else {
            ctx.cls.numfavoriteservers = 0;
            ctx.cls.nummplayerservers = 0;
            ctx.cls.numglobalservers = 0;
            ctx.cls.numGlobalServerAddresses = 0;
        }
        FS_FCloseFile(fileIn)?;
    }
    Ok(())
}

/*
====================
LAN_SaveServersToCache
====================
*/
pub unsafe fn LAN_SaveServersToCache() -> ComResult<()> {
    lan_save_servers_to_cache(CLIENT.get())
}

pub unsafe fn lan_save_servers_to_cache(ctx: &mut Client) -> ComResult<()> {
    let size: c_int;
    let fileOut: fileHandle_t = FS_SV_FOpenFileWrite(c!("servercache.dat"))?;
    FS_Write(addr_of!(ctx.cls.numglobalservers) as *const c_void, size_of::<c_int>() as c_int, fileOut)?;
    FS_Write(addr_of!(ctx.cls.nummplayerservers) as *const c_void, size_of::<c_int>() as c_int, fileOut)?;
    FS_Write(addr_of!(ctx.cls.numfavoriteservers) as *const c_void, size_of::<c_int>() as c_int, fileOut)?;
    size = (size_of_val(&ctx.cls.globalServers)
        + size_of_val(&ctx.cls.favoriteServers)
        + size_of_val(&ctx.cls.mplayerServers)) as c_int;
    FS_Write(addr_of!(size) as *const c_void, size_of::<c_int>() as c_int, fileOut)?;
    FS_Write(addr_of!(ctx.cls.globalServers) as *const c_void, size_of_val(&ctx.cls.globalServers) as c_int, fileOut)?;
    FS_Write(
        addr_of!(ctx.cls.mplayerServers) as *const c_void,
        size_of_val(&ctx.cls.mplayerServers) as c_int,
        fileOut,
    )?;
    FS_Write(
        addr_of!(ctx.cls.favoriteServers) as *const c_void,
        size_of_val(&ctx.cls.favoriteServers) as c_int,
        fileOut,
    )?;
    FS_FCloseFile(fileOut)?;
    Ok(())
}

/*
====================
LAN_ResetPings
====================
*/
pub unsafe fn LAN_ResetPings(source: c_int) {
    lan_reset_pings(CLIENT.get(), source)
}

pub fn lan_reset_pings(ctx: &mut Client, source: c_int) {
    if let Some(servers) = lan_servers(ctx, source) {
        for server in servers {
            server.ping = -1;
        }
    }
}

/// A source's whole server array, None for an unknown source.
fn lan_servers(ctx: &mut Client, source: c_int) -> Option<&mut [serverInfo_t]> {
    match source {
        AS_LOCAL => Some(&mut ctx.cls.localServers),
        AS_MPLAYER => Some(&mut ctx.cls.mplayerServers),
        AS_GLOBAL => Some(&mut ctx.cls.globalServers),
        AS_FAVORITES => Some(&mut ctx.cls.favoriteServers),
        _ => None,
    }
}

/// The server list and its count for a source (the C's switch of
/// LAN_AddServer and LAN_RemoveServer); NULLs for an unknown source.
fn lan_list(ctx: &mut Client, source: c_int) -> (*mut c_int, *mut serverInfo_t) {
    match source {
        AS_LOCAL => (addr_of_mut!(ctx.cls.numlocalservers), addr_of_mut!(ctx.cls.localServers) as *mut serverInfo_t),
        AS_MPLAYER => {
            (addr_of_mut!(ctx.cls.nummplayerservers), addr_of_mut!(ctx.cls.mplayerServers) as *mut serverInfo_t)
        }
        AS_GLOBAL => (addr_of_mut!(ctx.cls.numglobalservers), addr_of_mut!(ctx.cls.globalServers) as *mut serverInfo_t),
        AS_FAVORITES => {
            (addr_of_mut!(ctx.cls.numfavoriteservers), addr_of_mut!(ctx.cls.favoriteServers) as *mut serverInfo_t)
        }
        _ => (null_mut(), null_mut()),
    }
}

/*
====================
LAN_AddServer
====================
*/
pub unsafe fn LAN_AddServer(source: c_int, name: *const c_char, address: *const c_char) -> c_int {
    lan_add_server(CLIENT.get(), source, name, address)
}

pub unsafe fn lan_add_server(ctx: &mut Client, source: c_int, name: *const c_char, address: *const c_char) -> c_int {
    let mut max: c_int;
    let mut adr: netadr_t = std::mem::zeroed();
    max = MAX_OTHER_SERVERS;

    let (count, servers) = lan_list(ctx, source);
    if source == AS_GLOBAL {
        max = MAX_GLOBAL_SERVERS;
    }
    if !servers.is_null() && *count < max {
        NET_StringToAdr(address, &mut adr);
        let mut i: c_int = 0;
        while i < *count {
            if NET_CompareAdr((*servers.add(i as usize)).adr, adr) != 0 {
                break;
            }
            i += 1;
        }
        if i >= *count {
            let s = &mut *servers.add(*count as usize);
            s.adr = adr;
            Q_strncpyz(s.hostName.as_mut_ptr(), name, size_of_val(&s.hostName) as c_int);
            s.visible = qtrue;
            *count += 1;
            return 1;
        }
        return 0;
    }
    -1
}

/*
====================
LAN_RemoveServer
====================
*/
pub unsafe fn LAN_RemoveServer(source: c_int, addr: *const c_char) {
    lan_remove_server(CLIENT.get(), source, addr)
}

pub unsafe fn lan_remove_server(ctx: &mut Client, source: c_int, addr: *const c_char) {
    let (count, servers) = lan_list(ctx, source);
    if !servers.is_null() {
        let mut comp: netadr_t = std::mem::zeroed();
        NET_StringToAdr(addr, &mut comp);
        for i in 0..*count {
            if NET_CompareAdr(comp, (*servers.add(i as usize)).adr) != 0 {
                let mut j = i;
                while j < *count - 1 {
                    Com_Memcpy(
                        servers.add(j as usize) as *mut c_void,
                        servers.add(j as usize + 1) as *const c_void,
                        size_of::<serverInfo_t>(),
                    );
                    j += 1;
                }
                *count -= 1;
                break;
            }
        }
    }
}

/*
====================
LAN_GetServerCount
====================
*/
pub unsafe fn LAN_GetServerCount(source: c_int) -> c_int {
    lan_get_server_count(CLIENT.get(), source)
}

pub fn lan_get_server_count(ctx: &mut Client, source: c_int) -> c_int {
    match source {
        AS_LOCAL => ctx.cls.numlocalservers,
        AS_MPLAYER => ctx.cls.nummplayerservers,
        AS_GLOBAL => ctx.cls.numglobalservers,
        AS_FAVORITES => ctx.cls.numfavoriteservers,
        _ => 0,
    }
}

/// The server `n` of a source when n is inside its array (the C's
/// repeated `if (n >= 0 && n < MAX_..._SERVERS)` switch), else NULL.
fn lan_server(ctx: &mut Client, source: c_int, n: c_int) -> Option<&mut serverInfo_t> {
    let u = n as usize;
    match source {
        AS_LOCAL if (0..MAX_OTHER_SERVERS).contains(&n) => Some(&mut ctx.cls.localServers[u]),
        AS_MPLAYER if (0..MAX_OTHER_SERVERS).contains(&n) => Some(&mut ctx.cls.mplayerServers[u]),
        AS_GLOBAL if (0..MAX_GLOBAL_SERVERS).contains(&n) => Some(&mut ctx.cls.globalServers[u]),
        AS_FAVORITES if (0..MAX_OTHER_SERVERS).contains(&n) => Some(&mut ctx.cls.favoriteServers[u]),
        _ => None,
    }
}

/*
====================
LAN_GetLocalServerAddressString
====================
*/
pub unsafe fn LAN_GetServerAddressString(source: c_int, n: c_int, buf: *mut c_char, buflen: c_int) {
    lan_get_server_address_string(CLIENT.get(), source, n, buf, buflen)
}

pub unsafe fn lan_get_server_address_string(
    ctx: &mut Client,
    source: c_int,
    n: c_int,
    buf: *mut c_char,
    buflen: c_int,
) {
    if let Some(server) = lan_server(ctx, source, n) {
        Q_strncpyz(buf, NET_AdrToString(server.adr), buflen);
        return;
    }
    *buf = 0;
}

/*
====================
LAN_GetServerInfo
====================
*/
pub unsafe fn LAN_GetServerInfo(source: c_int, n: c_int, buf: *mut c_char, buflen: c_int) {
    lan_get_server_info(CLIENT.get(), source, n, buf, buflen)
}

pub unsafe fn lan_get_server_info(ctx: &mut Client, source: c_int, n: c_int, buf: *mut c_char, buflen: c_int) {
    let mut info = [0 as c_char; MAX_STRING_CHARS as usize];
    let server = lan_server(ctx, source, n);
    info[0] = 0;
    let info_p = info.as_mut_ptr();
    if let (Some(server), false) = (server, buf.is_null()) {
        *buf = 0;
        Info_SetValueForKey(info_p, c!("hostname"), server.hostName.as_ptr());
        Info_SetValueForKey(info_p, c!("mapname"), server.mapName.as_ptr());
        Info_SetValueForKey(info_p, c!("clients"), va!(c!("%i"), server.clients));
        Info_SetValueForKey(info_p, c!("sv_maxclients"), va!(c!("%i"), server.maxClients));
        Info_SetValueForKey(info_p, c!("ping"), va!(c!("%i"), server.ping));
        Info_SetValueForKey(info_p, c!("minping"), va!(c!("%i"), server.minPing));
        Info_SetValueForKey(info_p, c!("maxping"), va!(c!("%i"), server.maxPing));
        Info_SetValueForKey(info_p, c!("game"), server.game.as_ptr());
        Info_SetValueForKey(info_p, c!("gametype"), va!(c!("%i"), server.gameType));
        Info_SetValueForKey(info_p, c!("nettype"), va!(c!("%i"), server.netType));
        Info_SetValueForKey(info_p, c!("addr"), NET_AdrToString(server.adr));
        Info_SetValueForKey(info_p, c!("punkbuster"), va!(c!("%i"), server.punkbuster));
        Q_strncpyz(buf, info_p, buflen);
    } else if !buf.is_null() {
        *buf = 0;
    }
}

/*
====================
LAN_GetServerPing
====================
*/
pub unsafe fn LAN_GetServerPing(source: c_int, n: c_int) -> c_int {
    lan_get_server_ping(CLIENT.get(), source, n)
}

pub fn lan_get_server_ping(ctx: &mut Client, source: c_int, n: c_int) -> c_int {
    lan_server(ctx, source, n).map_or(-1, |server| server.ping)
}

/*
====================
LAN_GetServerPtr
====================
*/
pub fn LAN_GetServerPtr(ctx: &mut Client, source: c_int, n: c_int) -> *mut serverInfo_t {
    lan_server(ctx, source, n).map_or(null_mut(), |server| server as *mut serverInfo_t)
}

/// The C's three-way compare of two ints
#[inline]
fn cmp3(a: c_int, b: c_int) -> c_int {
    if a < b {
        -1
    } else if a > b {
        1
    } else {
        0
    }
}

/*
====================
LAN_CompareServers
====================
*/
pub unsafe fn LAN_CompareServers(source: c_int, sortKey: c_int, sortDir: c_int, s1: c_int, s2: c_int) -> c_int {
    lan_compare_servers(CLIENT.get(), source, sortKey, sortDir, s1, s2)
}

pub unsafe fn lan_compare_servers(
    ctx: &mut Client,
    source: c_int,
    sortKey: c_int,
    sortDir: c_int,
    s1: c_int,
    s2: c_int,
) -> c_int {
    let mut res: c_int;

    let server1 = LAN_GetServerPtr(ctx, source, s1);
    let server2 = LAN_GetServerPtr(ctx, source, s2);
    if server1.is_null() || server2.is_null() {
        return 0;
    }
    let (server1, server2) = (&*server1, &*server2);

    res = 0;
    match sortKey {
        SORT_HOST => {
            res = Q_stricmp(server1.hostName.as_ptr(), server2.hostName.as_ptr());
        }

        SORT_MAP => {
            res = Q_stricmp(server1.mapName.as_ptr(), server2.mapName.as_ptr());
        }
        SORT_CLIENTS => {
            res = cmp3(server1.clients, server2.clients);
        }
        SORT_GAME => {
            res = cmp3(server1.gameType, server2.gameType);
        }
        SORT_PING => {
            res = cmp3(server1.ping, server2.ping);
        }
        _ => {}
    }

    if sortDir != 0 {
        if res < 0 {
            return 1;
        }
        if res > 0 {
            return -1;
        }
        return 0;
    }
    res
}

/*
====================
LAN_GetPingQueueCount
====================
*/
pub unsafe fn LAN_GetPingQueueCount() -> c_int {
    lan_get_ping_queue_count(CLIENT.get())
}

pub fn lan_get_ping_queue_count(ctx: &mut Client) -> c_int {
    get_ping_queue_count(ctx) as c_int
}

/*
====================
LAN_ClearPing
====================
*/
pub unsafe fn LAN_ClearPing(n: c_int) {
    lan_clear_ping(CLIENT.get(), n)
}

pub fn lan_clear_ping(ctx: &mut Client, n: c_int) {
    clear_ping(ctx, n as _);
}

/*
====================
LAN_GetPing
====================
*/
pub unsafe fn LAN_GetPing(n: c_int, buf: *mut c_char, buflen: c_int, pingtime: *mut c_int) {
    CL_GetPing(n as _, buf as _, buflen as _, pingtime as _);
}

/*
====================
LAN_GetPingInfo
====================
*/
pub unsafe fn LAN_GetPingInfo(n: c_int, buf: *mut c_char, buflen: c_int) {
    lan_get_ping_info(CLIENT.get(), n, buf, buflen)
}

pub unsafe fn lan_get_ping_info(ctx: &mut Client, n: c_int, buf: *mut c_char, buflen: c_int) {
    get_ping_info(ctx, n as _, buf as _, buflen as _);
}

/*
====================
LAN_MarkServerVisible
====================
*/
pub unsafe fn LAN_MarkServerVisible(source: c_int, n: c_int, visible: qboolean) {
    lan_mark_server_visible(CLIENT.get(), source, n, visible)
}

pub fn lan_mark_server_visible(ctx: &mut Client, source: c_int, n: c_int, visible: qboolean) {
    if n == -1 {
        if let Some(servers) = lan_servers(ctx, source) {
            for server in servers {
                server.visible = visible;
            }
        }
    } else if let Some(server) = lan_server(ctx, source, n) {
        server.visible = visible;
    }
}

/*
=======================
LAN_ServerIsVisible
=======================
*/
pub unsafe fn LAN_ServerIsVisible(source: c_int, n: c_int) -> c_int {
    lan_server_is_visible(CLIENT.get(), source, n)
}

pub fn lan_server_is_visible(ctx: &mut Client, source: c_int, n: c_int) -> c_int {
    lan_server(ctx, source, n).map_or(QFALSE, |server| server.visible as c_int)
}

/*
=======================
LAN_UpdateVisiblePings
=======================
*/
pub unsafe fn LAN_UpdateVisiblePings(source: c_int) -> c_int {
    CL_UpdateVisiblePings_f(source as _) as c_int
}

/*
====================
LAN_GetServerStatus
====================
*/
pub unsafe fn LAN_GetServerStatus(
    serverAddress: *mut c_char,
    serverStatus: *mut c_char,
    maxLen: c_int,
) -> ComResult<c_int> {
    Ok(lan_get_server_status(CLIENT.get(), serverAddress, serverStatus, maxLen)?)
}

pub unsafe fn lan_get_server_status(
    ctx: &mut Client,
    serverAddress: *mut c_char,
    serverStatus: *mut c_char,
    maxLen: c_int,
) -> ComResult<c_int> {
    Ok(server_status(ctx, serverAddress as _, serverStatus as _, maxLen as _)? as c_int)
}

/*
====================
GetClipboardData
====================
*/
pub unsafe fn GetClipboardData(buf: *mut c_char, buflen: c_int) {
    let cbd: *mut c_char;

    cbd = Sys_GetClipboardData();

    if cbd.is_null() {
        *buf = 0;
        return;
    }

    Q_strncpyz(buf, cbd, buflen);

    Z_Free(cbd as *mut c_void);
}

/*
====================
Key_KeynumToStringBuf
====================
*/
pub unsafe fn Key_KeynumToStringBuf(keynum: c_int, buf: *mut c_char, buflen: c_int) {
    Q_strncpyz(buf, Key_KeynumToString(keynum as _) as _, buflen);
}

/*
====================
Key_GetBindingBuf
====================
*/
pub unsafe fn Key_GetBindingBuf(keynum: c_int, buf: *mut c_char, buflen: c_int) {
    let value: *const c_char;

    value = Key_GetBinding(keynum as _) as _;
    if !value.is_null() {
        Q_strncpyz(buf, value, buflen);
    } else {
        *buf = 0;
    }
}

/*
====================
Key_GetCatcher
====================
*/
pub unsafe fn Key_GetCatcher() -> c_int {
    key_get_catcher(CLIENT.get())
}

pub fn key_get_catcher(ctx: &mut Client) -> c_int {
    ctx.cls.keyCatchers
}

/*
====================
Ket_SetCatcher
====================
*/
pub unsafe fn Key_SetCatcher(catcher: c_int) {
    key_set_catcher(CLIENT.get(), catcher)
}

pub fn key_set_catcher(ctx: &mut Client, catcher: c_int) {
    ctx.cls.keyCatchers = catcher;
}

/// The C's `Com_Memcpy(buf, key, 16); buf[16] = 0;`, cut to buflen when
/// it is under 17 (see the module doc).
unsafe fn copy_cdkey(buf: *mut c_char, buflen: c_int, key: *const c_char) {
    if buflen >= 17 {
        Com_Memcpy(buf as *mut c_void, key as *const c_void, 16);
        *buf.add(16) = 0;
    } else if buflen > 0 {
        Com_Memcpy(buf as *mut c_void, key as *const c_void, (buflen - 1) as usize);
        *buf.add((buflen - 1) as usize) = 0;
    }
}

/*
====================
CLUI_GetCDKey
====================
*/
pub unsafe fn CLUI_GetCDKey(buf: *mut c_char, buflen: c_int) -> ComResult<()> {
    let fs: *mut cvar_t;
    fs = Cvar_Get(c!("fs_game"), c!(""), CVAR_INIT | CVAR_SYSTEMINFO)?;
    let key = cl_cdkey();
    if UI_usesUniqueCDKey()? != 0 && !fs.is_null() && *(*fs).string != 0 {
        copy_cdkey(buf, buflen, key.add(16));
    } else {
        copy_cdkey(buf, buflen, key);
    }
    Ok(())
}

/*
====================
CLUI_SetCDKey
====================
*/
pub unsafe fn CLUI_SetCDKey(buf: *const c_char) -> ComResult<()> {
    let fs: *mut cvar_t;
    fs = Cvar_Get(c!("fs_game"), c!(""), CVAR_INIT | CVAR_SYSTEMINFO)?;
    let key = cl_cdkey();
    if UI_usesUniqueCDKey()? != 0 && !fs.is_null() && *(*fs).string != 0 {
        Com_Memcpy(key.add(16) as *mut c_void, buf as *const c_void, 16);
        *key.add(32) = 0;
        // set the flag so the fle will be written at the next opportunity
        cvar_modifiedFlags.fetch_or(CVAR_ARCHIVE, Relaxed);
    } else {
        Com_Memcpy(key as *mut c_void, buf as *const c_void, 16);
        // set the flag so the fle will be written at the next opportunity
        cvar_modifiedFlags.fetch_or(CVAR_ARCHIVE, Relaxed);
    }
    Ok(())
}

/*
====================
GetConfigString
====================
*/
pub unsafe fn GetConfigString(index: c_int, buf: *mut c_char, size: c_int) -> c_int {
    get_config_string(CLIENT.get(), index, buf, size)
}

pub unsafe fn get_config_string(ctx: &mut Client, index: c_int, buf: *mut c_char, size: c_int) -> c_int {
    let offset: c_int;

    if !(0..MAX_CONFIGSTRINGS).contains(&index) {
        return QFALSE;
    }

    offset = ctx.cl.gameState.stringOffsets[index as usize];
    if offset == 0 {
        if size != 0 {
            *buf = 0;
        }
        return QFALSE;
    }

    Q_strncpyz(buf, ctx.cl.gameState.stringData.as_ptr().offset(offset as isize), size);

    QTRUE
}

/*
====================
CL_UISystemCalls

The ui module is making a system call
====================
*/
pub unsafe fn CL_UISystemCalls(vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    // args[x]; VMF(x) = the float in args[x]'s low 32 bits
    let a = |x: usize| args[x];
    // a fixed-size input the engine reads (bounds-checked; NULL passes):
    // a vec3, or a `T` (vm.arg_ptr::<T>)
    let v3 = |x: usize| vm.arg_ptr::<vec3_t>(args, x).map(|p| p as *mut f32);
    // an output buffer whose element count `cnt` cuts to what fits
    let vbuf = |x: usize| vm.arg_raw(args[x]);
    // checked pointers (see the module doc): a C string, a block of len
    // bytes, the count args[k] of size-byte elements cut to what fits
    let vms = |x: usize| vm.arg_string(args, x, usize::MAX);
    let out = |x: usize, len: usize| vm.arg_block(args, x, len);
    let cnt = |x: usize, k: usize, size: usize| vm.arg_count(args, x, args[k] as c_int, size);
    let len = |k: usize| (args[k] as c_int).max(0) as usize;
    const VEC3: usize = size_of::<vec3_t>();
    const INT: usize = size_of::<c_int>();
    let vmf = |x: usize| f32::from_bits(args[x] as i32 as u32);

    // switch on the whole intptr_t: anything outside the enum is the default
    let num = args[0];
    let n: uiImport_t = if (0..=c_int::MAX as isize).contains(&num) { num as uiImport_t } else { u32::MAX };

    Ok(match n {
        UI_ERROR => {
            let s = vms(1)?;
            return com_err!(ERR_DROP as c_int, c!("%s"), s);
        }

        UI_PRINT => {
            let s = vms(1)?;
            com_printf!(c!("%s"), s);
            0
        }

        UI_MILLISECONDS => Sys_Milliseconds() as isize,

        UI_CVAR_REGISTER => {
            Cvar_Register(out(1, size_of::<vmCvar_t>())? as _, vms(2)?, vms(3)?, a(4) as c_int)?;
            0
        }

        UI_CVAR_UPDATE => {
            Cvar_Update(out(1, size_of::<vmCvar_t>())? as _)?;
            0
        }

        UI_CVAR_SET => {
            Cvar_Set(vms(1)?, vms(2)?)?;
            0
        }

        UI_CVAR_VARIABLEVALUE => FloatAsInt(Cvar_VariableValue(vms(1)?)) as isize,

        UI_CVAR_VARIABLESTRINGBUFFER => {
            Cvar_VariableStringBuffer(vms(1)?, vbuf(2) as _, cnt(2, 3, 1));
            0
        }

        UI_CVAR_SETVALUE => {
            Cvar_SetValue(vms(1)?, vmf(2))?;
            0
        }

        UI_CVAR_RESET => {
            Cvar_Reset(vms(1)?)?;
            0
        }

        UI_CVAR_CREATE => {
            Cvar_Get(vms(1)?, vms(2)?, a(3) as c_int)?;
            0
        }

        UI_CVAR_INFOSTRINGBUFFER => {
            Cvar_InfoStringBuffer(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1));
            0
        }

        UI_ARGC => Cmd_Argc() as isize,

        UI_ARGV => {
            Cmd_ArgvBuffer(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1));
            0
        }

        UI_CMD_EXECUTETEXT => {
            qcommon::cmd::cbuf_execute_text(a(1) as c_int, vms(2)?)?;
            0
        }

        UI_FS_FOPENFILE => FS_FOpenFileByMode(vms(1)?, out(2, INT)? as _, a(3) as fsMode_t)? as isize,

        UI_FS_READ => {
            FS_Read2(out(1, len(2))?, a(2) as c_int, a(3) as fileHandle_t)?;
            0
        }

        UI_FS_WRITE => {
            FS_Write(out(1, len(2))?, a(2) as c_int, a(3) as fileHandle_t)?;
            0
        }

        UI_FS_FCLOSEFILE => {
            FS_FCloseFile(a(1) as fileHandle_t)?;
            0
        }

        UI_FS_GETFILELIST => FS_GetFileList(vms(1)?, vms(2)?, vbuf(3) as _, cnt(3, 4, 1))? as isize,

        UI_FS_SEEK => FS_Seek(a(1) as fileHandle_t, a(2) as c_long, a(3) as c_int)? as isize,

        UI_R_REGISTERMODEL => client!().re.unwrap().RegisterModel(vms(1)?) as isize,

        UI_R_REGISTERSKIN => client!().re.unwrap().RegisterSkin(vms(1)?) as isize,

        UI_R_REGISTERSHADERNOMIP => client!().re.unwrap().RegisterShaderNoMip(vms(1)?) as isize,

        UI_R_CLEARSCENE => {
            client!().re.unwrap().ClearScene();
            0
        }

        UI_R_ADDREFENTITYTOSCENE => {
            client!().re.unwrap().AddRefEntityToScene(vm.arg_ptr::<refEntity_t>(args, 1)?);
            0
        }

        UI_R_ADDPOLYTOSCENE => {
            client!().re.unwrap().AddPolyToScene(
                a(1) as qhandle_t,
                a(2) as c_int,
                out(3, len(2) * size_of::<polyVert_t>())? as _,
                1,
            );
            0
        }

        UI_R_ADDLIGHTTOSCENE => {
            client!().re.unwrap().AddLightToScene(v3(1)? as _, vmf(2), vmf(3), vmf(4), vmf(5));
            0
        }

        UI_R_RENDERSCENE => {
            client!().re.unwrap().RenderScene(vm.arg_ptr::<refdef_t>(args, 1)?);
            0
        }

        UI_R_SETCOLOR => {
            client!().re.unwrap().SetColor(vm.arg_ptr::<[f32; 4]>(args, 1)? as _);
            0
        }

        UI_R_DRAWSTRETCHPIC => {
            client!().re.unwrap().DrawStretchPic(
                vmf(1),
                vmf(2),
                vmf(3),
                vmf(4),
                vmf(5),
                vmf(6),
                vmf(7),
                vmf(8),
                a(9) as qhandle_t,
            );
            0
        }

        UI_R_MODELBOUNDS => {
            client!().re.unwrap().ModelBounds(a(1) as qhandle_t, out(2, VEC3)? as _, out(3, VEC3)? as _);
            0
        }

        UI_UPDATESCREEN => {
            SCR_UpdateScreen()?;
            0
        }

        UI_CM_LERPTAG => {
            client!().re.unwrap().LerpTag(
                out(1, size_of::<orientation_t>())? as _,
                a(2) as qhandle_t,
                a(3) as c_int,
                a(4) as c_int,
                vmf(5),
                vms(6)?,
            );
            0
        }

        UI_S_REGISTERSOUND => S_RegisterSound(vms(1)?, a(2) as _)? as isize,

        UI_S_STARTLOCALSOUND => {
            S_StartLocalSound(a(1) as _, a(2) as _)?;
            0
        }

        UI_KEY_KEYNUMTOSTRINGBUF => {
            Key_KeynumToStringBuf(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1));
            0
        }

        UI_KEY_GETBINDINGBUF => {
            Key_GetBindingBuf(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1));
            0
        }

        UI_KEY_SETBINDING => {
            Key_SetBinding(a(1) as _, vms(2)?)?;
            0
        }

        UI_KEY_ISDOWN => Key_IsDown(a(1) as _) as isize,

        UI_KEY_GETOVERSTRIKEMODE => Key_GetOverstrikeMode() as isize,

        UI_KEY_SETOVERSTRIKEMODE => {
            Key_SetOverstrikeMode(a(1) as _);
            0
        }

        UI_KEY_CLEARSTATES => {
            Key_ClearStates()?;
            0
        }

        UI_KEY_GETCATCHER => Key_GetCatcher() as isize,

        UI_KEY_SETCATCHER => {
            Key_SetCatcher(a(1) as c_int);
            0
        }

        UI_GETCLIPBOARDDATA => {
            GetClipboardData(vbuf(1) as _, cnt(1, 2, 1));
            0
        }

        UI_GETCLIENTSTATE => {
            GetClientState(out(1, size_of::<uiClientState_t>())? as _);
            0
        }

        UI_GETGLCONFIG => {
            CL_GetGlconfig(out(1, size_of::<glconfig_t>())? as _);
            0
        }

        UI_GETCONFIGSTRING => GetConfigString(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1)) as isize,

        UI_LAN_LOADCACHEDSERVERS => {
            LAN_LoadCachedServers()?;
            0
        }

        UI_LAN_SAVECACHEDSERVERS => {
            LAN_SaveServersToCache()?;
            0
        }

        UI_LAN_ADDSERVER => LAN_AddServer(a(1) as c_int, vms(2)?, vms(3)?) as isize,

        UI_LAN_REMOVESERVER => {
            LAN_RemoveServer(a(1) as c_int, vms(2)?);
            0
        }

        UI_LAN_GETPINGQUEUECOUNT => LAN_GetPingQueueCount() as isize,

        UI_LAN_CLEARPING => {
            LAN_ClearPing(a(1) as c_int);
            0
        }

        UI_LAN_GETPING => {
            LAN_GetPing(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1), out(4, INT)? as _);
            0
        }

        UI_LAN_GETPINGINFO => {
            LAN_GetPingInfo(a(1) as c_int, vbuf(2) as _, cnt(2, 3, 1));
            0
        }

        UI_LAN_GETSERVERCOUNT => LAN_GetServerCount(a(1) as c_int) as isize,

        UI_LAN_GETSERVERADDRESSSTRING => {
            LAN_GetServerAddressString(a(1) as c_int, a(2) as c_int, vbuf(3) as _, cnt(3, 4, 1));
            0
        }

        UI_LAN_GETSERVERINFO => {
            LAN_GetServerInfo(a(1) as c_int, a(2) as c_int, vbuf(3) as _, cnt(3, 4, 1));
            0
        }

        UI_LAN_GETSERVERPING => LAN_GetServerPing(a(1) as c_int, a(2) as c_int) as isize,

        UI_LAN_MARKSERVERVISIBLE => {
            LAN_MarkServerVisible(a(1) as c_int, a(2) as c_int, a(3) as qboolean);
            0
        }

        UI_LAN_SERVERISVISIBLE => LAN_ServerIsVisible(a(1) as c_int, a(2) as c_int) as isize,

        UI_LAN_UPDATEVISIBLEPINGS => LAN_UpdateVisiblePings(a(1) as c_int) as isize,

        UI_LAN_RESETPINGS => {
            LAN_ResetPings(a(1) as c_int);
            0
        }

        UI_LAN_SERVERSTATUS => LAN_GetServerStatus(vms(1)?, vbuf(2) as _, cnt(2, 3, 1))? as isize,

        UI_LAN_COMPARESERVERS => {
            LAN_CompareServers(a(1) as c_int, a(2) as c_int, a(3) as c_int, a(4) as c_int, a(5) as c_int) as isize
        }

        UI_MEMORY_REMAINING => Hunk_MemoryRemaining() as isize,

        UI_GET_CDKEY => {
            CLUI_GetCDKey(vbuf(1) as _, cnt(1, 2, 1))?;
            0
        }

        UI_SET_CDKEY => {
            CLUI_SetCDKey(out(1, 16)? as _)?;
            0
        }

        UI_SET_PBCLSTATUS => 0,

        UI_R_REGISTERFONT => {
            client!().re.unwrap().RegisterFont(vms(1)?, a(2) as c_int, out(3, size_of::<fontInfo_t>())? as _);
            0
        }

        UI_MEMSET => {
            Com_Memset(out(1, a(3) as usize)?, a(2) as c_int, a(3) as usize);
            0
        }

        UI_MEMCPY => {
            Com_Memcpy(out(1, a(3) as usize)?, out(2, a(3) as usize)?, a(3) as usize);
            0
        }

        UI_STRNCPY => {
            strncpy(out(1, a(3) as usize)? as _, vm.arg_string(args, 2, a(3) as usize)?, a(3) as usize);
            a(1)
        }

        UI_SIN => FloatAsInt((vmf(1) as f64).sin() as f32) as isize,

        UI_COS => FloatAsInt((vmf(1) as f64).cos() as f32) as isize,

        UI_ATAN2 => FloatAsInt((vmf(1) as f64).atan2(vmf(2) as f64) as f32) as isize,

        UI_SQRT => FloatAsInt(vmf(1).sqrt()) as isize,

        UI_FLOOR => FloatAsInt(floor_as_gcc(vmf(1))) as isize,

        UI_CEIL => FloatAsInt(ceil_as_gcc(vmf(1))) as isize,

        UI_PC_ADD_GLOBAL_DEFINE => qcommon::host::server().pc_add_global_define(vms(1)?) as isize,
        UI_PC_LOAD_SOURCE => qcommon::host::server().pc_load_source_handle(vms(1)?) as isize,
        UI_PC_FREE_SOURCE => qcommon::host::server().pc_free_source_handle(a(1) as c_int) as isize,
        UI_PC_READ_TOKEN => {
            qcommon::host::server().pc_read_token_handle(a(1) as c_int, out(2, size_of::<pc_token_t>())? as _) as isize
        }
        UI_PC_SOURCE_FILE_AND_LINE => pc_source_file_and_line(vm, args)?,

        UI_S_STOPBACKGROUNDTRACK => {
            S_StopBackgroundTrack()?;
            0
        }
        UI_S_STARTBACKGROUNDTRACK => {
            S_StartBackgroundTrack(vms(1)?, vms(2)?)?;
            0
        }

        UI_REAL_TIME => Com_RealTime(out(1, size_of::<qtime_t>())? as _) as isize,

        UI_CIN_PLAYCINEMATIC => {
            com_dprintf!(c!("UI_CIN_PlayCinematic\n"));
            CIN_PlayCinematic(vms(1)?, a(2) as _, a(3) as _, a(4) as _, a(5) as _, a(6) as _)? as isize
        }

        UI_CIN_STOPCINEMATIC => CIN_StopCinematic(a(1) as _)? as isize,

        UI_CIN_RUNCINEMATIC => CIN_RunCinematic(a(1) as _)? as isize,

        UI_CIN_DRAWCINEMATIC => {
            CIN_DrawCinematic(a(1) as _);
            0
        }

        UI_CIN_SETEXTENTS => {
            CIN_SetExtents(a(1) as _, a(2) as _, a(3) as _, a(4) as _, a(5) as _);
            0
        }

        UI_R_REMAP_SHADER => {
            client!().re.unwrap().RemapShader(vms(1)?, vms(2)?, vms(3)?);
            0
        }

        UI_VERIFY_CDKEY => CL_CDKeyValidate(vms(1)?, vms(2)?) as isize,

        _ => {
            return com_err!(ERR_DROP as c_int, c!("Bad UI system trap: %i"), num as c_int);
        }
    })
}

/*
====================
CL_ShutdownUI
====================
*/
pub unsafe fn CL_ShutdownUI() -> ComResult<()> {
    client!().cls.keyCatchers &= !KEYCATCH_UI;
    client!().cls.uiStarted = qfalse;
    if client!().uivm.is_null() {
        return Ok(());
    }
    ui_shutdown()?;
    vm_free(client!().uivm);
    client!().uivm = null_mut();
    Ok(())
}

/*
====================
CL_InitUI
====================
*/
const UI_OLD_API_VERSION: c_int = 4;

pub unsafe fn CL_InitUI() -> ComResult<()> {
    let v: c_int;
    let interpret: vmInterpret_t;

    // load the dll or bytecode
    if client!().cl_connectedToPureServer != 0 {
        // if sv_pure is set we only allow qvms to be loaded
        interpret = VMI_COMPILED;
    } else {
        interpret = c_ftou(Cvar_VariableValue(c!("vm_ui")));
    }
    client!().uivm = vm_create(c!("ui"), CL_UISystemCalls, ModuleImports::Ui(&UI_IMPORTS), interpret)?;
    if client!().uivm.is_null() {
        return com_err!(ERR_FATAL as c_int, c!("VM_Create on UI failed"));
    }

    // sanity check
    v = ui_get_api_version()?;
    if v == UI_OLD_API_VERSION {
        //		Com_Printf(S_COLOR_YELLOW "WARNING: loading old Quake III Arena User Interface version %d\n", v );
        // init for this gamestate
        ui_init(client!().cls.state >= CA_AUTHORIZING && client!().cls.state < CA_ACTIVE)?;
    } else if v != UI_API_VERSION {
        return com_err!(ERR_DROP as c_int, c!("User Interface is version %d, expected %d"), v, UI_API_VERSION);
        // cls.uiStarted = qfalse; (after the Com_Error: never reached)
    } else {
        // init for this gamestate
        ui_init(client!().cls.state >= CA_AUTHORIZING && client!().cls.state < CA_ACTIVE)?;
    }
    Ok(())
}

pub unsafe fn UI_usesUniqueCDKey() -> ComResult<c_int> {
    if !client!().uivm.is_null() {
        Ok(ui_has_unique_cd_key()? as c_int)
    } else {
        Ok(QFALSE)
    }
}

/*
====================
UI_GameCommand

See if the current console command is claimed by the ui
====================
*/
pub unsafe fn UI_GameCommand() -> ComResult<c_int> {
    if client!().uivm.is_null() {
        return Ok(QFALSE);
    }

    Ok(ui_console_command(client!().cls.realtime)? as c_int)
}

// ---- the native ui's imports (q3shared's UiImports): each method is
// CL_UISystemCalls' case, with the module's references and slices where a
// QVM passes offsets into its memory ----

/// What VM_Create hands the native ui
pub(crate) static UI_IMPORTS: &dyn UiImports = &UiSyscalls;

struct UiSyscalls;

impl UiImports for UiSyscalls {
    fn Print(&self, string: &CStr) -> ComResult<()> {
        unsafe { com_printf!(c!("%s"), string.as_ptr()) };
        Ok(())
    }

    fn Error(&self, string: &CStr) -> ComResult<()> {
        com_err!(ERR_DROP as c_int, c!("%s"), string.as_ptr())
    }

    fn Milliseconds(&self) -> ComResult<c_int> {
        unsafe { Ok(Sys_Milliseconds() as c_int) }
    }

    fn Cvar_Register(&self, cvar: Option<&mut vmCvar_t>, var_name: &CStr, value: &CStr, flags: c_int) -> ComResult<()> {
        unsafe {
            Cvar_Register((ptr::om(cvar)) as _, ptr::cs(var_name), ptr::cs(value), flags as c_int)?;
            Ok(())
        }
    }

    fn Cvar_Update(&self, cvar: &mut vmCvar_t) -> ComResult<()> {
        unsafe {
            Cvar_Update((ptr::m(cvar)) as _)?;
            Ok(())
        }
    }

    fn Cvar_Set(&self, var_name: &CStr, value: &CStr) -> ComResult<()> {
        unsafe {
            Cvar_Set(ptr::cs(var_name), ptr::cs(value))?;
            Ok(())
        }
    }

    fn Cvar_VariableValue(&self, var_name: &CStr) -> ComResult<f32> {
        Ok(unsafe { Cvar_VariableValue(var_name.as_ptr()) })
    }

    fn Cvar_VariableStringBuffer(&self, var_name: &CStr, buffer: &mut [c_char]) -> ComResult<()> {
        unsafe {
            Cvar_VariableStringBuffer(ptr::cs(var_name), buffer.as_mut_ptr() as _, ptr::len(buffer));
            Ok(())
        }
    }

    fn Cvar_SetValue(&self, var_name: &CStr, value: f32) -> ComResult<()> {
        unsafe {
            Cvar_SetValue(ptr::cs(var_name), value)?;
            Ok(())
        }
    }

    fn Cvar_Reset(&self, name: &CStr) -> ComResult<()> {
        unsafe {
            Cvar_Reset(ptr::cs(name))?;
            Ok(())
        }
    }

    fn Argc(&self) -> ComResult<c_int> {
        Ok(Cmd_Argc())
    }

    fn Argv(&self, n: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        unsafe {
            Cmd_ArgvBuffer(n as c_int, buffer.as_mut_ptr() as _, ptr::len(buffer));
            Ok(())
        }
    }

    fn Cmd_ExecuteText(&self, exec_when: c_int, text: &CStr) -> ComResult<()> {
        unsafe {
            qcommon::cmd::cbuf_execute_text(exec_when as c_int, ptr::cs(text))?;
            Ok(())
        }
    }

    fn FS_FOpenFile(&self, qpath: &CStr, f: Option<&mut fileHandle_t>, mode: fsMode_t) -> ComResult<c_int> {
        unsafe { Ok(FS_FOpenFileByMode(ptr::cs(qpath), (ptr::om(f)) as _, mode as fsMode_t)? as c_int) }
    }

    fn FS_Read(&self, buffer: &mut [u8], f: fileHandle_t) -> ComResult<()> {
        unsafe {
            FS_Read2(buffer.as_mut_ptr() as _, ptr::len(buffer) as c_int, f as fileHandle_t)?;
            Ok(())
        }
    }

    fn FS_Write(&self, buffer: &[u8], f: fileHandle_t) -> ComResult<()> {
        unsafe {
            FS_Write(buffer.as_ptr() as _, ptr::len(buffer) as c_int, f as fileHandle_t)?;
            Ok(())
        }
    }

    fn FS_FCloseFile(&self, f: fileHandle_t) -> ComResult<()> {
        unsafe {
            FS_FCloseFile(f as fileHandle_t)?;
            Ok(())
        }
    }

    fn FS_GetFileList(&self, path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> ComResult<c_int> {
        unsafe {
            Ok(FS_GetFileList(ptr::cs(path), ptr::cs(extension), listbuf.as_mut_ptr() as _, ptr::len(listbuf))?
                as c_int)
        }
    }

    fn FS_Seek(&self, f: fileHandle_t, offset: c_long, origin: c_int) -> ComResult<c_int> {
        unsafe { Ok(FS_Seek(f as fileHandle_t, offset as c_long, origin as c_int)? as c_int) }
    }

    fn R_RegisterModel(&self, name: &CStr) -> ComResult<qhandle_t> {
        unsafe { Ok(client!().re.unwrap().RegisterModel(ptr::cs(name)) as qhandle_t) }
    }

    fn R_RegisterSkin(&self, name: &CStr) -> ComResult<qhandle_t> {
        unsafe { Ok(client!().re.unwrap().RegisterSkin(ptr::cs(name)) as qhandle_t) }
    }

    fn R_RegisterFont(&self, fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().RegisterFont(ptr::cs(fontName), pointSize as c_int, (ptr::m(font)) as _);
            Ok(())
        }
    }

    fn R_RegisterShaderNoMip(&self, name: &CStr) -> ComResult<qhandle_t> {
        unsafe { Ok(client!().re.unwrap().RegisterShaderNoMip(ptr::cs(name)) as qhandle_t) }
    }

    fn R_ClearScene(&self) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().ClearScene();
            Ok(())
        }
    }

    fn R_AddRefEntityToScene(&self, re: &refEntity_t) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().AddRefEntityToScene(ptr::r(re));
            Ok(())
        }
    }

    fn R_AddPolyToScene(&self, hShader: qhandle_t, verts: &[polyVert_t]) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().AddPolyToScene(
                hShader as qhandle_t,
                ptr::len(verts) as c_int,
                verts.as_ptr() as _,
                1,
            );
            Ok(())
        }
    }

    fn R_AddLightToScene(&self, org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().AddLightToScene((ptr::r(org)) as _, intensity, r, g, b);
            Ok(())
        }
    }

    fn R_RenderScene(&self, fd: &refdef_t) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().RenderScene(ptr::r(fd));
            Ok(())
        }
    }

    fn R_SetColor(&self, rgba: Option<&vec4_t>) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().SetColor((ptr::or(rgba)) as _);
            Ok(())
        }
    }

    fn R_DrawStretchPic(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        s1: f32,
        t1: f32,
        s2: f32,
        t2: f32,
        hShader: qhandle_t,
    ) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().DrawStretchPic(x, y, w, h, s1, t1, s2, t2, hShader as qhandle_t);
            Ok(())
        }
    }

    fn R_ModelBounds(&self, model: clipHandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().ModelBounds(model as qhandle_t, (ptr::m(mins)) as _, (ptr::m(maxs)) as _);
            Ok(())
        }
    }

    fn UpdateScreen(&self) -> ComResult<()> {
        unsafe {
            SCR_UpdateScreen()?;
            Ok(())
        }
    }

    fn CM_LerpTag(
        &self,
        tag: &mut orientation_t,
        mod_: clipHandle_t,
        startFrame: c_int,
        endFrame: c_int,
        frac: f32,
        tagName: &CStr,
    ) -> ComResult<c_int> {
        unsafe {
            client!().re.unwrap().LerpTag(
                (ptr::m(tag)) as _,
                mod_ as qhandle_t,
                startFrame as c_int,
                endFrame as c_int,
                frac,
                ptr::cs(tagName),
            );
            Ok(0 as c_int)
        }
    }

    fn S_StartLocalSound(&self, sfx: sfxHandle_t, channelNum: c_int) -> ComResult<()> {
        unsafe {
            S_StartLocalSound(sfx as _, channelNum as _)?;
            Ok(())
        }
    }

    fn S_RegisterSound(&self, sample: &CStr, compressed: bool) -> ComResult<sfxHandle_t> {
        unsafe { Ok(S_RegisterSound(ptr::cs(sample), compressed as _)? as sfxHandle_t) }
    }

    fn Key_KeynumToStringBuf(&self, keynum: c_int, buf: &mut [c_char]) -> ComResult<()> {
        unsafe {
            Key_KeynumToStringBuf(keynum as c_int, buf.as_mut_ptr() as _, ptr::len(buf));
            Ok(())
        }
    }

    fn Key_GetBindingBuf(&self, keynum: c_int, buf: &mut [c_char]) -> ComResult<()> {
        unsafe {
            Key_GetBindingBuf(keynum as c_int, buf.as_mut_ptr() as _, ptr::len(buf));
            Ok(())
        }
    }

    fn Key_SetBinding(&self, keynum: c_int, binding: &CStr) -> ComResult<()> {
        unsafe {
            Key_SetBinding(keynum as _, ptr::cs(binding))?;
            Ok(())
        }
    }

    fn Key_IsDown(&self, keynum: c_int) -> ComResult<bool> {
        unsafe { Ok((Key_IsDown(keynum as _)) != 0) }
    }

    fn Key_GetOverstrikeMode(&self) -> ComResult<bool> {
        unsafe { Ok((Key_GetOverstrikeMode()) != 0) }
    }

    fn Key_SetOverstrikeMode(&self, state: bool) -> ComResult<()> {
        unsafe {
            Key_SetOverstrikeMode(state as _);
            Ok(())
        }
    }

    fn Key_ClearStates(&self) -> ComResult<()> {
        unsafe {
            Key_ClearStates()?;
            Ok(())
        }
    }

    fn Key_GetCatcher(&self) -> ComResult<c_int> {
        unsafe { Ok(Key_GetCatcher() as c_int) }
    }

    fn Key_SetCatcher(&self, catcher: c_int) -> ComResult<()> {
        unsafe {
            Key_SetCatcher(catcher as c_int);
            Ok(())
        }
    }

    fn GetClipboardData(&self, buf: &mut [c_char]) -> ComResult<()> {
        unsafe {
            GetClipboardData(buf.as_mut_ptr() as _, ptr::len(buf));
            Ok(())
        }
    }

    fn GetClientState(&self, state: &mut uiClientState_t) -> ComResult<()> {
        unsafe {
            GetClientState((ptr::m(state)) as _);
            Ok(())
        }
    }

    fn GetGlconfig(&self, glconfig: &mut glconfig_t) -> ComResult<()> {
        unsafe {
            CL_GetGlconfig((ptr::m(glconfig)) as _);
            Ok(())
        }
    }

    fn GetConfigString(&self, index: c_int, buff: &mut [c_char]) -> ComResult<c_int> {
        unsafe { Ok(GetConfigString(index as c_int, buff.as_mut_ptr() as _, ptr::len(buff)) as c_int) }
    }

    fn LAN_GetServerCount(&self, source: c_int) -> ComResult<c_int> {
        unsafe { Ok(LAN_GetServerCount(source as c_int) as c_int) }
    }

    fn LAN_GetServerAddressString(&self, source: c_int, n: c_int, buf: &mut [c_char]) -> ComResult<()> {
        unsafe {
            LAN_GetServerAddressString(source as c_int, n as c_int, buf.as_mut_ptr() as _, ptr::len(buf));
            Ok(())
        }
    }

    fn LAN_GetServerInfo(&self, source: c_int, n: c_int, buf: &mut [c_char]) -> ComResult<()> {
        unsafe {
            LAN_GetServerInfo(source as c_int, n as c_int, buf.as_mut_ptr() as _, ptr::len(buf));
            Ok(())
        }
    }

    fn LAN_GetServerPing(&self, source: c_int, n: c_int) -> ComResult<c_int> {
        unsafe { Ok(LAN_GetServerPing(source as c_int, n as c_int) as c_int) }
    }

    fn LAN_GetPingQueueCount(&self) -> ComResult<c_int> {
        unsafe { Ok(LAN_GetPingQueueCount() as c_int) }
    }

    fn LAN_ServerStatus(&self, serverAddress: Option<&CStr>, serverStatus: Option<&mut [c_char]>) -> ComResult<c_int> {
        let (p, n) = serverStatus.map_or((null_mut(), 0), |b| (b.as_mut_ptr(), ptr::len(b)));
        unsafe { LAN_GetServerStatus(ptr::ocs(serverAddress), p, n) }
    }

    fn LAN_SaveCachedServers(&self) -> ComResult<()> {
        unsafe {
            LAN_SaveServersToCache()?;
            Ok(())
        }
    }

    fn LAN_LoadCachedServers(&self) -> ComResult<()> {
        unsafe {
            LAN_LoadCachedServers()?;
            Ok(())
        }
    }

    fn LAN_ResetPings(&self, n: c_int) -> ComResult<()> {
        unsafe {
            LAN_ResetPings(n as c_int);
            Ok(())
        }
    }

    fn LAN_ClearPing(&self, n: c_int) -> ComResult<()> {
        unsafe {
            LAN_ClearPing(n as c_int);
            Ok(())
        }
    }

    fn LAN_GetPing(&self, n: c_int, buf: &mut [c_char], pingtime: &mut c_int) -> ComResult<()> {
        unsafe {
            LAN_GetPing(n as c_int, buf.as_mut_ptr() as _, ptr::len(buf), (ptr::m(pingtime)) as _);
            Ok(())
        }
    }

    fn LAN_GetPingInfo(&self, n: c_int, buf: &mut [c_char]) -> ComResult<()> {
        unsafe {
            LAN_GetPingInfo(n as c_int, buf.as_mut_ptr() as _, ptr::len(buf));
            Ok(())
        }
    }

    fn LAN_MarkServerVisible(&self, source: c_int, n: c_int, visible: bool) -> ComResult<()> {
        unsafe {
            LAN_MarkServerVisible(source as c_int, n as c_int, visible as qboolean);
            Ok(())
        }
    }

    fn LAN_ServerIsVisible(&self, source: c_int, n: c_int) -> ComResult<c_int> {
        unsafe { Ok(LAN_ServerIsVisible(source as c_int, n as c_int) as c_int) }
    }

    fn LAN_UpdateVisiblePings(&self, source: c_int) -> ComResult<bool> {
        unsafe { Ok((LAN_UpdateVisiblePings(source as c_int)) != 0) }
    }

    fn LAN_AddServer(&self, source: c_int, name: &CStr, addr: &CStr) -> ComResult<c_int> {
        unsafe { Ok(LAN_AddServer(source as c_int, ptr::cs(name), ptr::cs(addr)) as c_int) }
    }

    fn LAN_RemoveServer(&self, source: c_int, addr: &CStr) -> ComResult<()> {
        unsafe {
            LAN_RemoveServer(source as c_int, ptr::cs(addr));
            Ok(())
        }
    }

    fn LAN_CompareServers(
        &self,
        source: c_int,
        sortKey: c_int,
        sortDir: c_int,
        s1: c_int,
        s2: c_int,
    ) -> ComResult<c_int> {
        unsafe {
            Ok(LAN_CompareServers(source as c_int, sortKey as c_int, sortDir as c_int, s1 as c_int, s2 as c_int)
                as isize as c_int)
        }
    }

    fn MemoryRemaining(&self) -> ComResult<c_int> {
        unsafe { Ok(Hunk_MemoryRemaining() as c_int) }
    }

    fn GetCDKey(&self, buf: &mut [c_char]) -> ComResult<()> {
        unsafe {
            CLUI_GetCDKey(buf.as_mut_ptr() as _, ptr::len(buf))?;
            Ok(())
        }
    }

    fn SetCDKey(&self, buf: &CStr) -> ComResult<()> {
        unsafe {
            CLUI_SetCDKey((ptr::cs(buf)) as _)?;
            Ok(())
        }
    }

    fn PC_AddGlobalDefine(&self, define: &CStr) -> ComResult<c_int> {
        unsafe { Ok(qcommon::host::server().pc_add_global_define(ptr::cs(define)) as c_int) }
    }

    fn PC_LoadSource(&self, filename: &CStr) -> ComResult<c_int> {
        unsafe { Ok(qcommon::host::server().pc_load_source_handle(ptr::cs(filename)) as c_int) }
    }

    fn PC_FreeSource(&self, handle: c_int) -> ComResult<c_int> {
        unsafe { Ok(qcommon::host::server().pc_free_source_handle(handle as c_int) as c_int) }
    }

    fn PC_ReadToken(&self, handle: c_int, pc_token: &mut pc_token_t) -> ComResult<c_int> {
        unsafe {
            Ok(qcommon::host::server().pc_read_token_handle(handle as c_int, (ptr::m(pc_token)) as _) as isize as c_int)
        }
    }

    unsafe fn PC_SourceFileAndLine(&self, handle: c_int, filename: *mut c_char, line: &mut c_int) -> ComResult<c_int> {
        Ok(qcommon::host::server().pc_source_file_and_line(handle, filename, line))
    }

    fn S_StopBackgroundTrack(&self) -> ComResult<()> {
        unsafe {
            S_StopBackgroundTrack()?;
            Ok(())
        }
    }

    fn S_StartBackgroundTrack(&self, intro: &CStr, loop_: &CStr) -> ComResult<()> {
        unsafe {
            S_StartBackgroundTrack(ptr::cs(intro), ptr::cs(loop_))?;
            Ok(())
        }
    }

    fn RealTime(&self, qtime: &mut qtime_t) -> ComResult<c_int> {
        unsafe { Ok(Com_RealTime((ptr::m(qtime)) as _) as c_int) }
    }

    fn CIN_PlayCinematic(
        &self,
        arg0: &CStr,
        xpos: c_int,
        ypos: c_int,
        width: c_int,
        height: c_int,
        bits: c_int,
    ) -> ComResult<c_int> {
        unsafe {
            com_dprintf!(c!("UI_CIN_PlayCinematic\n"));
            Ok(CIN_PlayCinematic(ptr::cs(arg0), xpos as _, ypos as _, width as _, height as _, bits as _)? as isize
                as c_int)
        }
    }

    fn CIN_StopCinematic(&self, handle: c_int) -> ComResult<e_status> {
        unsafe { Ok(CIN_StopCinematic(handle as _)? as e_status) }
    }

    fn CIN_RunCinematic(&self, handle: c_int) -> ComResult<e_status> {
        unsafe { Ok(CIN_RunCinematic(handle as _)? as e_status) }
    }

    fn CIN_DrawCinematic(&self, handle: c_int) -> ComResult<()> {
        unsafe {
            CIN_DrawCinematic(handle as _);
            Ok(())
        }
    }

    fn CIN_SetExtents(&self, handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) -> ComResult<()> {
        unsafe {
            CIN_SetExtents(handle as _, x as _, y as _, w as _, h as _);
            Ok(())
        }
    }

    fn R_RemapShader(&self, oldShader: &CStr, newShader: &CStr, timeOffset: &CStr) -> ComResult<()> {
        unsafe {
            client!().re.unwrap().RemapShader(ptr::cs(oldShader), ptr::cs(newShader), ptr::cs(timeOffset));
            Ok(())
        }
    }

    fn VerifyCDKey(&self, key: &CStr, chksum: Option<&CStr>) -> ComResult<bool> {
        Ok(unsafe { CL_CDKeyValidate(key.as_ptr(), ptr::ocs(chksum)) } != 0)
    }

    fn SetPbClStatus(&self, _status: c_int) -> ComResult<()> {
        Ok(())
    }
}

// ---- the client's calls into the ui: the native module's UiExports, or
// the QVM's vmMain ----

/// `native` for a native ui (inside vm_call_native), `qvm` (vm_call) for a
/// QVM
unsafe fn ui<R>(native: impl FnOnce(&dyn UiExports) -> R, qvm: impl FnOnce(*mut Vm) -> ComResult<R>) -> ComResult<R> {
    let vm = client!().uivm;
    match ui_exports(vm) {
        Some(u) => vm_call_native(vm, || native(u)),
        None => qvm(vm),
    }
}

/// UI_GETAPIVERSION
pub(crate) unsafe fn ui_get_api_version() -> ComResult<c_int> {
    ui(|u| u.GetApiVersion(), |vm| Ok(vm_call(vm, UI_GETAPIVERSION as c_int, &[])? as c_int))
}

/// UI_INIT
pub(crate) unsafe fn ui_init(inGameLoad: bool) -> ComResult<()> {
    ui(|u| u.Init(inGameLoad), |vm| vm_call(vm, UI_INIT as c_int, &[inGameLoad as c_int]).map(drop))
}

/// UI_SHUTDOWN
pub(crate) unsafe fn ui_shutdown() -> ComResult<()> {
    ui(|u| u.Shutdown(), |vm| vm_call(vm, UI_SHUTDOWN as c_int, &[]).map(drop))
}

/// UI_KEY_EVENT
pub(crate) unsafe fn ui_key_event(key: c_int, down: bool) -> ComResult<()> {
    ui(|u| u.KeyEvent(key, down), |vm| vm_call(vm, UI_KEY_EVENT as c_int, &[key, down as c_int]).map(drop))
}

/// UI_MOUSE_EVENT
pub(crate) unsafe fn ui_mouse_event(dx: c_int, dy: c_int) -> ComResult<()> {
    ui(|u| u.MouseEvent(dx, dy), |vm| vm_call(vm, UI_MOUSE_EVENT as c_int, &[dx, dy]).map(drop))
}

/// UI_REFRESH
pub(crate) unsafe fn ui_refresh(realtime: c_int) -> ComResult<()> {
    ui(|u| u.Refresh(realtime), |vm| vm_call(vm, UI_REFRESH as c_int, &[realtime]).map(drop))
}

/// UI_IS_FULLSCREEN
pub(crate) unsafe fn ui_is_fullscreen() -> ComResult<bool> {
    ui(|u| u.IsFullscreen(), |vm| Ok(vm_call(vm, UI_IS_FULLSCREEN as c_int, &[])? as c_int != 0))
}

/// UI_SET_ACTIVE_MENU
pub(crate) unsafe fn ui_set_active_menu(menu: uiMenuCommand_t) -> ComResult<()> {
    ui(|u| u.SetActiveMenu(menu), |vm| vm_call(vm, UI_SET_ACTIVE_MENU as c_int, &[menu as c_int]).map(drop))
}

/// UI_CONSOLE_COMMAND
pub(crate) unsafe fn ui_console_command(realTime: c_int) -> ComResult<bool> {
    ui(|u| u.ConsoleCommand(realTime), |vm| Ok(vm_call(vm, UI_CONSOLE_COMMAND as c_int, &[realTime])? as c_int != 0))
}

/// UI_DRAW_CONNECT_SCREEN
pub(crate) unsafe fn ui_draw_connect_screen(overlay: bool) -> ComResult<()> {
    ui(
        |u| u.DrawConnectScreen(overlay),
        |vm| vm_call(vm, UI_DRAW_CONNECT_SCREEN as c_int, &[overlay as c_int]).map(drop),
    )
}

/// UI_HASUNIQUECDKEY
pub(crate) unsafe fn ui_has_unique_cd_key() -> ComResult<bool> {
    ui(|u| u.HasUniqueCDKey(), |vm| Ok(vm_call(vm, UI_HASUNIQUECDKEY as c_int, &[])? == qtrue as isize))
}
