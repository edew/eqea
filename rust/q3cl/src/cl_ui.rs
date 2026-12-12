//! cl_ui.c: the client's side of the user interface module (ui): the
//! server browser lists (LAN_*), the cached server list, the key catcher,
//! the cd key, ui load/unload and the ui's system call table.
//!
//! Ported line for line. CL_UISystemCalls keeps the C's trap numbering and
//! argument handling: pointers through the calling Vm's bounds-checked
//! accessors (arg_read, arg_write, arg_string ...), floats as the int bits in
//! the low 32 bits of the intptr_t (VMF), float results returned as their
//! bits (FloatAsInt). sin, cos and atan2 compute in double, as the C calls
//! them, and narrow to float; floor, ceil and sqrt as gcc compiles them,
//! narrowed to float (a NaN comes back untouched).
//!
//! The state: CL_UISystemCalls is an entry point and enters the client's
//! state; the UI_* calls into the module (`ui_*`) take the guard and
//! release the state while the module runs. The native ui's imports
//! ([`UI_IMPORTS`]) enter it per call.
//!
//! A structure a trap passes by pointer (refEntity_t, refdef_t, polyVert_t,
//! vmCvar_t in; the font, glconfig, client state, tag, token and time out) is
//! encoded to and from the module's bytes, field by field, in the C's 32-bit
//! layout (see `Rd` and `Wr`).
//!
//! Found in the C (bounds the port stops at, or where it pins down what
//! the C leaves to the compiler):
//! - CLUI_GetCDKey ignores buflen and always writes 17 bytes (16 key bytes
//!   and buf[16] = 0). The port does the same for buflen >= 17 (the ui
//!   passes 17); for a smaller buflen it writes a terminated key cut to
//!   buflen (nothing for buflen <= 0).
//! - CLUI_SetCDKey copies 16 bytes from the module's buffer whatever the
//!   string's length (reading past a shorter string, inside the module's
//!   memory). Kept for a bytecode module; the native ui's string is padded
//!   with NULs to 16.
//! - The trap pointers and lengths come from the module unchecked: the C
//!   masks the start of a bytecode module's pointer into its data segment,
//!   then reads or writes as many bytes as the call says, past the
//!   segment's end if the module asks. The port stops at the end:
//!   UI_MEMSET/MEMCPY/STRNCPY, UI_FS_READ/WRITE, the structs read and
//!   written, the cd key read (16 bytes), the poly read and C strings that
//!   cross it are ERR_DROP; the (buffer, size) outputs (UI_ARGV, the cvar,
//!   key, LAN, clipboard, configstring and cd key buffers) are cut to what
//!   fits.
//! - CL_InitUI converts Cvar_VariableValue("vm_ui") (a float) to the
//!   vmInterpret_t enum (unsigned): negative or huge values are undefined;
//!   the port converts as x86-64 does (c_ftou).
//! - LAN_AddServer and LAN_RemoveServer leave `count` NULL for an unknown
//!   source, but only dereference it when `servers` is set: no fault.
//! - FloatAsInt type-puns through a pointer (an aliasing violation); the
//!   port takes the float's bits.
//! - UI_MEMORY_REMAINING: there is no hunk; the port reports all of it free.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use crate::cl_parse::cstring_of;
use crate::shared::c_ftou;
use crate::types::{enter, set_uivm, uivm, ClGuard, ClState};
use q3shared::com_err;
use q3shared::error::ComResult;
use q3shared::q_shared::{Info_SetValueForKey, Q_stricmp, Q_strncpyz};
use q3shared::FloatAsInt;
use q3types::*;
use std::ffi::{c_char, c_int, c_long, CStr};
use std::mem::size_of;
use std::sync::atomic::Ordering::Relaxed;

use crate::cl_cgame::{ceil_as_gcc, floor_as_gcc};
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
use crate::snd_dma::{S_RegisterSound, S_StartBackgroundTrack, S_StartLocalSound, S_StopBackgroundTrack};
use q3shared::modules::{UiExports, UiImports};
use qcommon::cmd::{Cbuf_ExecuteText, Cmd_Argc, Cmd_ArgvBuffer};
use qcommon::common::{cl_cdkey, cl_cdkey_edit, Com_RealTime};
use qcommon::cvar::{
    cvar_modifiedFlags, Cvar_Get, Cvar_InfoStringBuffer, Cvar_Register, Cvar_Reset, Cvar_Set, Cvar_SetValue,
    Cvar_Update, Cvar_VariableStringBuffer, Cvar_VariableValue,
};
use qcommon::files::{
    FS_FCloseFile, FS_FOpenFileByMode, FS_GetFileList, FS_Read, FS_SV_FOpenFileRead, FS_SV_FOpenFileWrite, FS_Seek,
    FS_Write,
};
use qcommon::host::{platform, server, ModuleImports};
use qcommon::net_chan::{NET_AdrToString, NET_CompareAdr, NET_StringToAdr};
use qcommon::vm::{ui_exports, vm_call, vm_call_native, vm_create, vm_free, SyscallArgs, Vm, VmHandle};

// ---- the module's bytes: the C's structs in a 32-bit module's layout ----

/// A reader over the bytes of one struct (always read at its full size)
struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Rd<'a> {
    fn new(b: &'a [u8]) -> Self {
        Rd { b, p: 0 }
    }
    fn word(&mut self) -> [u8; 4] {
        let w = [self.b[self.p], self.b[self.p + 1], self.b[self.p + 2], self.b[self.p + 3]];
        self.p += 4;
        w
    }
    fn i(&mut self) -> c_int {
        c_int::from_le_bytes(self.word())
    }
    fn f(&mut self) -> f32 {
        f32::from_le_bytes(self.word())
    }
    fn v3(&mut self) -> [f32; 3] {
        [self.f(), self.f(), self.f()]
    }
    fn raw<const N: usize>(&mut self) -> [u8; N] {
        let mut a = [0u8; N];
        a.copy_from_slice(&self.b[self.p..self.p + N]);
        self.p += N;
        a
    }
    fn chars<const N: usize>(&mut self) -> [c_char; N] {
        self.raw::<N>().map(|c| c as c_char)
    }
}

/// A writer of one struct's bytes
struct Wr(Vec<u8>);

impl Wr {
    fn new() -> Self {
        Wr(Vec::new())
    }
    fn i(&mut self, v: c_int) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn v3(&mut self, v: &[f32; 3]) {
        for x in v {
            self.f(*x);
        }
    }
    fn raw(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v);
    }
    fn chars(&mut self, v: &[c_char]) {
        self.0.extend(v.iter().map(|&c| c as u8));
    }
}

const REF_ENTITY_SIZE: usize = 140;
const REFDEF_SIZE: usize = 368;
const POLY_VERT_SIZE: usize = 24;
const VMCVAR_SIZE: usize = 272;
const _: () = assert!(size_of::<refEntity_t>() == REF_ENTITY_SIZE);
const _: () = assert!(size_of::<refdef_t>() == REFDEF_SIZE);
const _: () = assert!(size_of::<polyVert_t>() == POLY_VERT_SIZE);
const _: () = assert!(size_of::<vmCvar_t>() == VMCVAR_SIZE);
const _: () = assert!(size_of::<serverInfo_t>() == SERVER_INFO_SIZE);
const _: () = assert!(size_of::<glconfig_t>() == 11332);
const _: () = assert!(size_of::<uiClientState_t>() == 3084);
const _: () = assert!(size_of::<fontInfo_t>() == 20548);
const _: () = assert!(size_of::<pc_token_t>() == 1040);
const _: () = assert!(size_of::<orientation_t>() == 48);
const _: () = assert!(size_of::<qtime_t>() == 36);

fn dec_ref_entity(b: &[u8]) -> refEntity_t {
    let mut r = Rd::new(b);
    let mut e = refEntity_t::default();
    e.reType = r.i() as _;
    e.renderfx = r.i();
    e.hModel = r.i();
    e.lightingOrigin = r.v3();
    e.shadowPlane = r.f();
    for axis in e.axis.iter_mut() {
        *axis = r.v3();
    }
    e.nonNormalizedAxes = r.i() as _;
    e.origin = r.v3();
    e.frame = r.i();
    e.oldorigin = r.v3();
    e.oldframe = r.i();
    e.backlerp = r.f();
    e.skinNum = r.i();
    e.customSkin = r.i();
    e.customShader = r.i();
    e.shaderRGBA = r.raw();
    e.shaderTexCoord = [r.f(), r.f()];
    e.shaderTime = r.f();
    e.radius = r.f();
    e.rotation = r.f();
    e
}

fn dec_refdef(b: &[u8]) -> refdef_t {
    let mut r = Rd::new(b);
    let mut d = refdef_t::default();
    d.x = r.i();
    d.y = r.i();
    d.width = r.i();
    d.height = r.i();
    d.fov_x = r.f();
    d.fov_y = r.f();
    d.vieworg = r.v3();
    for axis in d.viewaxis.iter_mut() {
        *axis = r.v3();
    }
    d.time = r.i();
    d.rdflags = r.i();
    d.areamask = r.raw();
    for t in d.text.iter_mut() {
        *t = r.chars();
    }
    d
}

fn dec_poly_verts(b: &[u8]) -> Vec<polyVert_t> {
    b.chunks_exact(POLY_VERT_SIZE)
        .map(|c| {
            let mut r = Rd::new(c);
            polyVert_t { xyz: r.v3(), st: [r.f(), r.f()], modulate: r.raw() }
        })
        .collect()
}

fn dec_vmcvar(b: &[u8]) -> vmCvar_t {
    let mut r = Rd::new(b);
    vmCvar_t { handle: r.i(), modificationCount: r.i(), value: r.f(), integer: r.i(), string: r.chars() }
}

fn enc_vmcvar(v: &vmCvar_t) -> Vec<u8> {
    let mut w = Wr::new();
    w.i(v.handle);
    w.i(v.modificationCount);
    w.f(v.value);
    w.i(v.integer);
    w.chars(&v.string);
    debug_assert_eq!(w.0.len(), size_of::<vmCvar_t>());
    w.0
}

fn enc_orientation(o: &orientation_t) -> Vec<u8> {
    let mut w = Wr::new();
    w.v3(&o.origin);
    for a in &o.axis {
        w.v3(a);
    }
    debug_assert_eq!(w.0.len(), size_of::<orientation_t>());
    w.0
}

fn enc_font(f: &fontInfo_t) -> Vec<u8> {
    let mut w = Wr::new();
    for g in f.glyphs.iter() {
        w.i(g.height);
        w.i(g.top);
        w.i(g.bottom);
        w.i(g.pitch);
        w.i(g.xSkip);
        w.i(g.imageWidth);
        w.i(g.imageHeight);
        w.f(g.s);
        w.f(g.t);
        w.f(g.s2);
        w.f(g.t2);
        w.i(g.glyph);
        w.chars(&g.shaderName);
    }
    w.f(f.glyphScale);
    w.chars(&f.name);
    debug_assert_eq!(w.0.len(), size_of::<fontInfo_t>());
    w.0
}

fn enc_glconfig(c: &glconfig_t) -> Vec<u8> {
    let mut w = Wr::new();
    w.chars(&c.renderer_string);
    w.chars(&c.vendor_string);
    w.chars(&c.version_string);
    w.chars(&c.extensions_string);
    w.i(c.maxTextureSize);
    w.i(c.maxActiveTextures);
    w.i(c.colorBits);
    w.i(c.depthBits);
    w.i(c.stencilBits);
    w.i(c.driverType as c_int);
    w.i(c.hardwareType as c_int);
    w.i(c.deviceSupportsGamma as c_int);
    w.i(c.textureCompression as c_int);
    w.i(c.textureEnvAddAvailable as c_int);
    w.i(c.vidWidth);
    w.i(c.vidHeight);
    w.f(c.windowAspect);
    w.i(c.displayFrequency);
    w.i(c.isFullscreen as c_int);
    w.i(c.stereoEnabled as c_int);
    w.i(c.smpActive as c_int);
    debug_assert_eq!(w.0.len(), size_of::<glconfig_t>());
    w.0
}

fn enc_client_state(s: &uiClientState_t) -> Vec<u8> {
    let mut w = Wr::new();
    w.i(s.connState as c_int);
    w.i(s.connectPacketCount);
    w.i(s.clientNum);
    w.chars(&s.servername);
    w.chars(&s.updateInfoString);
    w.chars(&s.messageString);
    debug_assert_eq!(w.0.len(), size_of::<uiClientState_t>());
    w.0
}

fn enc_qtime(t: &qtime_t) -> Vec<u8> {
    let mut w = Wr::new();
    for v in [t.tm_sec, t.tm_min, t.tm_hour, t.tm_mday, t.tm_mon, t.tm_year, t.tm_wday, t.tm_yday, t.tm_isdst] {
        w.i(v);
    }
    debug_assert_eq!(w.0.len(), size_of::<qtime_t>());
    w.0
}

fn enc_pc_token(t: &pc_token_t) -> Vec<u8> {
    let mut w = Wr::new();
    w.i(t.type_);
    w.i(t.subtype);
    w.i(t.intvalue);
    w.f(t.floatvalue);
    w.chars(&t.string);
    debug_assert_eq!(w.0.len(), size_of::<pc_token_t>());
    w.0
}

/// The server cache's record: the C struct as it lies in memory
const SERVER_INFO_SIZE: usize = 152;

fn enc_server(s: &serverInfo_t, w: &mut Wr) {
    w.raw(&s.adr.to_bytes());
    w.chars(&s.hostName);
    w.chars(&s.mapName);
    w.chars(&s.game);
    for v in [s.netType, s.gameType, s.clients, s.maxClients, s.minPing, s.maxPing, s.ping, s.visible as c_int, s.punkbuster]
    {
        w.i(v);
    }
}

fn dec_server(b: &[u8]) -> serverInfo_t {
    let mut r = Rd::new(b);
    let adr = netadr_t::from_bytes(&r.raw::<{ netadr_t::WIRE_SIZE }>());
    serverInfo_t {
        adr,
        hostName: r.chars(),
        mapName: r.chars(),
        game: r.chars(),
        netType: r.i(),
        gameType: r.i(),
        clients: r.i(),
        maxClients: r.i(),
        minPing: r.i(),
        maxPing: r.i(),
        ping: r.i(),
        visible: r.i() as _,
        punkbuster: r.i(),
    }
}

/// The bytes at argument `i` (`n` of them), as a buffer `f` fills; written
/// back after (what `f` leaves alone is what was there)
fn with_block<R>(
    vm: &Vm,
    args: &SyscallArgs,
    i: usize,
    n: usize,
    f: impl FnOnce(&mut [c_char]) -> R,
) -> ComResult<R> {
    let mut b: Vec<c_char> = vm.arg_read(args, i, n)?.into_iter().map(|c| c as c_char).collect();
    let r = f(&mut b);
    let bytes: Vec<u8> = b.iter().map(|&c| c as u8).collect();
    vm.arg_write(args, i, &bytes)?;
    Ok(r)
}

/// An output buffer at argument `i` whose size is argument `k`, cut to what
/// fits in the module's memory
fn with_out<R>(
    vm: &Vm,
    args: &SyscallArgs,
    i: usize,
    k: usize,
    f: impl FnOnce(&mut [c_char]) -> R,
) -> ComResult<R> {
    let n = vm.arg_count(args, i, args[k] as c_int, 1).max(0) as usize;
    with_block(vm, args, i, n, f)
}

/// The C string in a CStr's own bytes plus its NUL, as a buffer
fn cs_chars(s: &CStr) -> Vec<c_char> {
    s.to_bytes_with_nul().iter().map(|&c| c as c_char).collect()
}

/*
====================
GetClientState
====================
*/
pub fn GetClientState(cl: &ClState) -> uiClientState_t {
    let mut state = uiClientState_t::default();
    state.connectPacketCount = cl.clc.connectPacketCount;
    state.connState = cl.cls.state;
    Q_strncpyz(&mut state.servername, &cstring_of(&cl.cls.servername));
    Q_strncpyz(&mut state.updateInfoString, &cstring_of(&cl.cls.updateInfoString));
    Q_strncpyz(&mut state.messageString, &cstring_of(&cl.clc.serverMessage));
    state.clientNum = cl.cl.snap.ps.clientNum;
    state
}

/*
====================
LAN_LoadCachedServers
====================
*/
pub fn LAN_LoadCachedServers(cl: &mut ClState) -> ComResult<()> {
    cl.cls.numfavoriteservers = 0;
    cl.cls.nummplayerservers = 0;
    cl.cls.numglobalservers = 0;
    cl.cls.numGlobalServerAddresses = 0;
    let (len, file_in) = FS_SV_FOpenFileRead(c"servercache.dat")?;
    if len != 0 {
        let int = || -> ComResult<c_int> {
            let mut b = [0u8; 4];
            FS_Read(&mut b, file_in)?;
            Ok(c_int::from_ne_bytes(b))
        };
        cl.cls.numglobalservers = int()?;
        cl.cls.nummplayerservers = int()?;
        cl.cls.numfavoriteservers = int()?;
        let size = int()?;
        let total = cl.cls.globalServers.len() + cl.cls.favoriteServers.len() + cl.cls.mplayerServers.len();
        if size as usize == total * SERVER_INFO_SIZE {
            let mut bytes = vec![0u8; size as usize];
            FS_Read(&mut bytes, file_in)?;
            let mut records = bytes.chunks_exact(SERVER_INFO_SIZE).map(dec_server);
            for list in [&mut cl.cls.globalServers[..], &mut cl.cls.mplayerServers[..], &mut cl.cls.favoriteServers[..]] {
                for s in list.iter_mut() {
                    if let Some(r) = records.next() {
                        *s = r;
                    }
                }
            }
        } else {
            cl.cls.numfavoriteservers = 0;
            cl.cls.nummplayerservers = 0;
            cl.cls.numglobalservers = 0;
            cl.cls.numGlobalServerAddresses = 0;
        }
        FS_FCloseFile(file_in)?;
    }
    Ok(())
}

/*
====================
LAN_SaveServersToCache
====================
*/
pub fn LAN_SaveServersToCache(cl: &mut ClState) -> ComResult<()> {
    let file_out = FS_SV_FOpenFileWrite(c"servercache.dat")?;
    let total = cl.cls.globalServers.len() + cl.cls.favoriteServers.len() + cl.cls.mplayerServers.len();
    let mut w = Wr::new();
    w.i(cl.cls.numglobalservers);
    w.i(cl.cls.nummplayerservers);
    w.i(cl.cls.numfavoriteservers);
    w.i((total * SERVER_INFO_SIZE) as c_int);
    FS_Write(&w.0, file_out)?;
    let mut w = Wr::new();
    for list in [&cl.cls.globalServers[..], &cl.cls.mplayerServers[..], &cl.cls.favoriteServers[..]] {
        for s in list {
            enc_server(s, &mut w);
        }
    }
    FS_Write(&w.0, file_out)?;
    FS_FCloseFile(file_out)?;
    Ok(())
}

/*
====================
LAN_ResetPings
====================
*/
pub fn LAN_ResetPings(cl: &mut ClState, source: c_int) {
    if let Some((_, servers)) = lan_list(cl, source) {
        for server in servers {
            server.ping = -1;
        }
    }
}

/// A source's server count and whole server array (the C's switch of
/// LAN_AddServer and LAN_RemoveServer); None for an unknown source.
fn lan_list(cl: &mut ClState, source: c_int) -> Option<(&mut c_int, &mut [serverInfo_t])> {
    match source {
        AS_LOCAL => Some((&mut cl.cls.numlocalservers, &mut cl.cls.localServers[..])),
        AS_MPLAYER => Some((&mut cl.cls.nummplayerservers, &mut cl.cls.mplayerServers[..])),
        AS_GLOBAL => Some((&mut cl.cls.numglobalservers, &mut cl.cls.globalServers[..])),
        AS_FAVORITES => Some((&mut cl.cls.numfavoriteservers, &mut cl.cls.favoriteServers[..])),
        _ => None,
    }
}

/// The address NET_StringToAdr leaves for a string that is none (NA_BAD)
fn adr_of(s: &CStr) -> netadr_t {
    NET_StringToAdr(s).unwrap_or(netadr_t { type_: NA_BAD, ..Default::default() })
}

/*
====================
LAN_AddServer
====================
*/
pub fn LAN_AddServer(cl: &mut ClState, source: c_int, name: &CStr, address: &CStr) -> c_int {
    let max = if source == AS_GLOBAL { MAX_GLOBAL_SERVERS } else { MAX_OTHER_SERVERS };

    if let Some((count, servers)) = lan_list(cl, source) {
        if (0..max).contains(count) {
            let adr = adr_of(address);
            let n = *count as usize;
            if !servers[..n].iter().any(|s| NET_CompareAdr(s.adr, adr) != 0) {
                let s = &mut servers[n];
                s.adr = adr;
                Q_strncpyz(&mut s.hostName, name);
                s.visible = qtrue;
                *count += 1;
                return 1;
            }
            return 0;
        }
    }
    -1
}

/*
====================
LAN_RemoveServer
====================
*/
pub fn LAN_RemoveServer(cl: &mut ClState, source: c_int, addr: &CStr) {
    if let Some((count, servers)) = lan_list(cl, source) {
        let comp = adr_of(addr);
        for i in 0..(*count).max(0) as usize {
            if NET_CompareAdr(comp, servers[i].adr) != 0 {
                servers.copy_within(i + 1..*count as usize, i);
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
pub fn LAN_GetServerCount(cl: &mut ClState, source: c_int) -> c_int {
    match source {
        AS_LOCAL => cl.cls.numlocalservers,
        AS_MPLAYER => cl.cls.nummplayerservers,
        AS_GLOBAL => cl.cls.numglobalservers,
        AS_FAVORITES => cl.cls.numfavoriteservers,
        _ => 0,
    }
}

/// The server `n` of a source when n is inside its array (the C's
/// repeated `if (n >= 0 && n < MAX_..._SERVERS)` switch), else None.
fn lan_server(cl: &mut ClState, source: c_int, n: c_int) -> Option<&mut serverInfo_t> {
    let u = n as usize;
    match source {
        AS_LOCAL if (0..MAX_OTHER_SERVERS).contains(&n) => Some(&mut cl.cls.localServers[u]),
        AS_MPLAYER if (0..MAX_OTHER_SERVERS).contains(&n) => Some(&mut cl.cls.mplayerServers[u]),
        AS_GLOBAL if (0..MAX_GLOBAL_SERVERS).contains(&n) => Some(&mut cl.cls.globalServers[u]),
        AS_FAVORITES if (0..MAX_OTHER_SERVERS).contains(&n) => Some(&mut cl.cls.favoriteServers[u]),
        _ => None,
    }
}

/*
====================
LAN_GetLocalServerAddressString
====================
*/
pub fn LAN_GetServerAddressString(cl: &mut ClState, source: c_int, n: c_int, buf: &mut [c_char]) {
    if let Some(server) = lan_server(cl, source, n) {
        Q_strncpyz(buf, &NET_AdrToString(server.adr));
        return;
    }
    if let Some(b) = buf.first_mut() {
        *b = 0;
    }
}

/*
====================
LAN_GetServerInfo
====================
*/
pub fn LAN_GetServerInfo(cl: &mut ClState, source: c_int, n: c_int, buf: &mut [c_char]) {
    let mut info = [0 as c_char; MAX_STRING_CHARS as usize];
    if let Some(server) = lan_server(cl, source, n) {
        if let Some(b) = buf.first_mut() {
            *b = 0;
        }
        Info_SetValueForKey(&mut info, c"hostname", &cstring_of(&server.hostName));
        Info_SetValueForKey(&mut info, c"mapname", &cstring_of(&server.mapName));
        Info_SetValueForKey(&mut info, c"clients", &va!(c"%i", server.clients));
        Info_SetValueForKey(&mut info, c"sv_maxclients", &va!(c"%i", server.maxClients));
        Info_SetValueForKey(&mut info, c"ping", &va!(c"%i", server.ping));
        Info_SetValueForKey(&mut info, c"minping", &va!(c"%i", server.minPing));
        Info_SetValueForKey(&mut info, c"maxping", &va!(c"%i", server.maxPing));
        Info_SetValueForKey(&mut info, c"game", &cstring_of(&server.game));
        Info_SetValueForKey(&mut info, c"gametype", &va!(c"%i", server.gameType));
        Info_SetValueForKey(&mut info, c"nettype", &va!(c"%i", server.netType));
        Info_SetValueForKey(&mut info, c"addr", &NET_AdrToString(server.adr));
        Info_SetValueForKey(&mut info, c"punkbuster", &va!(c"%i", server.punkbuster));
        Q_strncpyz(buf, &cstring_of(&info));
    } else if let Some(b) = buf.first_mut() {
        *b = 0;
    }
}

/*
====================
LAN_GetServerPing
====================
*/
pub fn LAN_GetServerPing(cl: &mut ClState, source: c_int, n: c_int) -> c_int {
    lan_server(cl, source, n).map_or(-1, |server| server.ping)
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
pub fn LAN_CompareServers(cl: &mut ClState, source: c_int, sortKey: c_int, sortDir: c_int, s1: c_int, s2: c_int) -> c_int {
    let server1 = lan_server(cl, source, s1).map(|s| *s);
    let server2 = lan_server(cl, source, s2).map(|s| *s);
    let (Some(server1), Some(server2)) = (server1, server2) else {
        return 0;
    };

    let mut res = 0;
    match sortKey {
        SORT_HOST => {
            res = Q_stricmp(&cstring_of(&server1.hostName), &cstring_of(&server2.hostName));
        }
        SORT_MAP => {
            res = Q_stricmp(&cstring_of(&server1.mapName), &cstring_of(&server2.mapName));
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
LAN_MarkServerVisible
====================
*/
pub fn LAN_MarkServerVisible(cl: &mut ClState, source: c_int, n: c_int, visible: qboolean) {
    if n == -1 {
        if let Some((_, servers)) = lan_list(cl, source) {
            for server in servers {
                server.visible = visible;
            }
        }
    } else if let Some(server) = lan_server(cl, source, n) {
        server.visible = visible;
    }
}

/*
=======================
LAN_ServerIsVisible
=======================
*/
pub fn LAN_ServerIsVisible(cl: &mut ClState, source: c_int, n: c_int) -> c_int {
    lan_server(cl, source, n).map_or(QFALSE, |server| server.visible as c_int)
}

const QFALSE: c_int = 0;

/*
====================
GetClipboardData
====================
*/
pub fn GetClipboardData(buf: &mut [c_char]) {
    match platform().get_clipboard_data() {
        None => {
            if let Some(b) = buf.first_mut() {
                *b = 0;
            }
        }
        Some(cbd) => Q_strncpyz(buf, &cbd),
    }
}

/*
====================
Key_KeynumToStringBuf
====================
*/
pub fn Key_KeynumToStringBuf(keynum: c_int, buf: &mut [c_char]) {
    Q_strncpyz(buf, &Key_KeynumToString(keynum));
}

/*
====================
Key_GetBindingBuf
====================
*/
pub fn Key_GetBindingBuf(keynum: c_int, buf: &mut [c_char]) {
    // no binding is the empty string
    Q_strncpyz(buf, &Key_GetBinding(keynum));
}

/*
====================
Key_GetCatcher
====================
*/
pub fn Key_GetCatcher(cl: &ClState) -> c_int {
    cl.cls.keyCatchers
}

/*
====================
Ket_SetCatcher
====================
*/
pub fn Key_SetCatcher(cl: &mut ClState, catcher: c_int) {
    cl.cls.keyCatchers = catcher;
}

/// The C's `Com_Memcpy(buf, key, 16); buf[16] = 0;`, cut to buflen when
/// it is under 17 (see the module doc).
fn copy_cdkey(buf: &mut [c_char], key: &[c_char]) {
    if buf.len() >= 17 {
        buf[..16].copy_from_slice(&key[..16]);
        buf[16] = 0;
    } else if !buf.is_empty() {
        let n = buf.len() - 1;
        buf[..n].copy_from_slice(&key[..n]);
        buf[n] = 0;
    }
}

/*
====================
CLUI_GetCDKey
====================
*/
pub fn CLUI_GetCDKey(g: &mut ClGuard, buf: &mut [c_char]) -> ComResult<()> {
    let fs = Cvar_Get(c"fs_game", c"", CVAR_INIT | CVAR_SYSTEMINFO)?;
    let key = cl_cdkey();
    if UI_usesUniqueCDKey(g)? != 0 && !fs.string().is_empty() {
        copy_cdkey(buf, &key[16..]);
    } else {
        copy_cdkey(buf, &key);
    }
    Ok(())
}

/*
====================
CLUI_SetCDKey
====================
*/
pub fn CLUI_SetCDKey(g: &mut ClGuard, buf: &[c_char; 16]) -> ComResult<()> {
    let fs = Cvar_Get(c"fs_game", c"", CVAR_INIT | CVAR_SYSTEMINFO)?;
    let unique = UI_usesUniqueCDKey(g)? != 0 && !fs.string().is_empty();
    cl_cdkey_edit(|key| {
        if unique {
            key[16..32].copy_from_slice(buf);
            key[32] = 0;
        } else {
            key[..16].copy_from_slice(buf);
        }
    });
    // set the flag so the fle will be written at the next opportunity
    cvar_modifiedFlags.fetch_or(CVAR_ARCHIVE, Relaxed);
    Ok(())
}

/*
====================
GetConfigString
====================
*/
pub fn GetConfigString(cl: &ClState, index: c_int, buf: &mut [c_char]) -> c_int {
    if !(0..MAX_CONFIGSTRINGS).contains(&index) {
        return QFALSE;
    }

    let offset = cl.cl.gameState.stringOffsets[index as usize];
    if offset == 0 {
        if let Some(b) = buf.first_mut() {
            *b = 0;
        }
        return QFALSE;
    }

    let data = cl.cl.gameState.stringData.get(offset.max(0) as usize..).unwrap_or(&[]);
    Q_strncpyz(buf, &cstring_of(data));

    qtrue as c_int
}

/*
====================
CL_UISystemCalls

The ui module is making a system call
====================
*/
pub fn CL_UISystemCalls(vm: &Vm, args: &SyscallArgs) -> ComResult<isize> {
    let mut g = enter();
    // args[x]; VMF(x) = the float in args[x]'s low 32 bits
    let a = |x: usize| args[x];
    // checked pointers (see the module doc): a C string, a block of len
    // bytes read, the count args[k] of one-byte elements cut to what fits
    let vms = |x: usize| vm.arg_string(args, x, usize::MAX);
    let len = |k: usize| (args[k] as c_int).max(0) as usize;
    let vmf = |x: usize| f32::from_bits(args[x] as i32 as u32);
    let null = |x: usize| vm.arg_is_null(args, x);
    // the renderer's entry points (a Copy of a &'static dyn)
    let g_re = g.re;
    let re = || g_re.expect("renderer");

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

        UI_MILLISECONDS => platform().milliseconds() as isize,

        UI_CVAR_REGISTER => {
            let (name, value) = (vms(2)?, vms(3)?);
            if null(1) {
                Cvar_Register(None, &name, &value, a(4) as c_int)?;
            } else {
                let mut cv = dec_vmcvar(&vm.arg_read(args, 1, VMCVAR_SIZE)?);
                Cvar_Register(Some(&mut cv), &name, &value, a(4) as c_int)?;
                vm.arg_write(args, 1, &enc_vmcvar(&cv))?;
            }
            0
        }

        UI_CVAR_UPDATE => {
            let mut cv = dec_vmcvar(&vm.arg_read(args, 1, VMCVAR_SIZE)?);
            Cvar_Update(&mut cv)?;
            vm.arg_write(args, 1, &enc_vmcvar(&cv))?;
            0
        }

        UI_CVAR_SET => {
            Cvar_Set(&vms(1)?, &vms(2)?)?;
            0
        }

        UI_CVAR_VARIABLEVALUE => FloatAsInt(Cvar_VariableValue(&vms(1)?)) as isize,

        UI_CVAR_VARIABLESTRINGBUFFER => {
            let name = vms(1)?;
            with_out(vm, args, 2, 3, |b| Cvar_VariableStringBuffer(&name, b))?;
            0
        }

        UI_CVAR_SETVALUE => {
            Cvar_SetValue(&vms(1)?, vmf(2))?;
            0
        }

        UI_CVAR_RESET => {
            Cvar_Reset(&vms(1)?)?;
            0
        }

        UI_CVAR_CREATE => {
            Cvar_Get(&vms(1)?, &vms(2)?, a(3) as c_int)?;
            0
        }

        UI_CVAR_INFOSTRINGBUFFER => {
            with_out(vm, args, 2, 3, |b| Cvar_InfoStringBuffer(a(1) as c_int, b))?;
            0
        }

        UI_ARGC => Cmd_Argc() as isize,

        UI_ARGV => {
            with_out(vm, args, 2, 3, |b| Cmd_ArgvBuffer(a(1) as c_int, b))?;
            0
        }

        UI_CMD_EXECUTETEXT => {
            let text = vms(2)?;
            g.released(|| Cbuf_ExecuteText(a(1) as c_int, &text))?;
            0
        }

        UI_FS_FOPENFILE => {
            let qpath = vms(1)?;
            let (r, f) = FS_FOpenFileByMode(&qpath, a(3) as fsMode_t)?;
            if null(2) {
                if f != 0 {
                    FS_FCloseFile(f)?;
                }
            } else if let Err(e) = vm.arg_write_ints(args, 2, &[f]) {
                if f != 0 {
                    FS_FCloseFile(f)?;
                }
                return Err(e);
            }
            r as isize
        }

        UI_FS_READ => {
            let mut buf = vm.arg_read(args, 1, len(2))?;
            let n = FS_Read(&mut buf, a(3) as fileHandle_t)?;
            vm.arg_write(args, 1, &buf[..(n.max(0) as usize).min(buf.len())])?;
            0
        }

        UI_FS_WRITE => {
            let data = vm.arg_read(args, 1, len(2))?;
            FS_Write(&data, a(3) as fileHandle_t)?;
            0
        }

        UI_FS_FCLOSEFILE => {
            FS_FCloseFile(a(1) as fileHandle_t)?;
            0
        }

        UI_FS_GETFILELIST => {
            let (path, ext) = (vms(1)?, vms(2)?);
            with_out(vm, args, 3, 4, |b| FS_GetFileList(&path, &ext, b))?? as isize
        }

        UI_FS_SEEK => FS_Seek(a(1) as fileHandle_t, a(2) as c_long, a(3) as c_int)? as isize,

        UI_R_REGISTERMODEL => re().RegisterModel(&vms(1)?) as isize,

        UI_R_REGISTERSKIN => re().RegisterSkin(&vms(1)?) as isize,

        UI_R_REGISTERSHADERNOMIP => re().RegisterShaderNoMip(&vms(1)?) as isize,

        UI_R_CLEARSCENE => {
            re().ClearScene();
            0
        }

        UI_R_ADDREFENTITYTOSCENE => {
            let ent = dec_ref_entity(&vm.arg_read(args, 1, REF_ENTITY_SIZE)?);
            re().AddRefEntityToScene(&ent);
            0
        }

        UI_R_ADDPOLYTOSCENE => {
            let verts = dec_poly_verts(&vm.arg_read(args, 3, len(2).saturating_mul(POLY_VERT_SIZE))?);
            re().AddPolyToScene(a(1) as qhandle_t, &verts, 1);
            0
        }

        UI_R_ADDLIGHTTOSCENE => {
            let org = vm.arg_floats(args, 1, 3)?;
            re().AddLightToScene(&[org[0], org[1], org[2]], vmf(2), vmf(3), vmf(4), vmf(5));
            0
        }

        UI_R_RENDERSCENE => {
            let fd = dec_refdef(&vm.arg_read(args, 1, REFDEF_SIZE)?);
            re().RenderScene(&fd);
            0
        }

        UI_R_SETCOLOR => {
            if null(1) {
                re().SetColor(None);
            } else {
                let c = vm.arg_floats(args, 1, 4)?;
                re().SetColor(Some(&[c[0], c[1], c[2], c[3]]));
            }
            0
        }

        UI_R_DRAWSTRETCHPIC => {
            re().DrawStretchPic(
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
            let (mut mins, mut maxs) = ([0.0f32; 3], [0.0f32; 3]);
            re().ModelBounds(a(1) as qhandle_t, &mut mins, &mut maxs);
            vm.arg_write_floats(args, 2, &mins)?;
            vm.arg_write_floats(args, 3, &maxs)?;
            0
        }

        UI_UPDATESCREEN => {
            SCR_UpdateScreen(&mut g)?;
            0
        }

        UI_CM_LERPTAG => {
            let mut tag = orientation_t::default();
            re().LerpTag(&mut tag, a(2) as qhandle_t, a(3) as c_int, a(4) as c_int, vmf(5), &vms(6)?);
            vm.arg_write(args, 1, &enc_orientation(&tag))?;
            0
        }

        UI_S_REGISTERSOUND => S_RegisterSound(&vms(1)?, a(2) as c_int)? as isize,

        UI_S_STARTLOCALSOUND => {
            S_StartLocalSound(a(1) as c_int, a(2) as c_int)?;
            0
        }

        UI_KEY_KEYNUMTOSTRINGBUF => {
            with_out(vm, args, 2, 3, |b| Key_KeynumToStringBuf(a(1) as c_int, b))?;
            0
        }

        UI_KEY_GETBINDINGBUF => {
            with_out(vm, args, 2, 3, |b| Key_GetBindingBuf(a(1) as c_int, b))?;
            0
        }

        UI_KEY_SETBINDING => {
            Key_SetBinding(a(1) as c_int, &vms(2)?);
            0
        }

        UI_KEY_ISDOWN => Key_IsDown(a(1) as c_int) as isize,

        UI_KEY_GETOVERSTRIKEMODE => Key_GetOverstrikeMode() as isize,

        UI_KEY_SETOVERSTRIKEMODE => {
            Key_SetOverstrikeMode(a(1) as c_int);
            0
        }

        UI_KEY_CLEARSTATES => {
            Key_ClearStates(&mut g)?;
            0
        }

        UI_KEY_GETCATCHER => Key_GetCatcher(&g) as isize,

        UI_KEY_SETCATCHER => {
            Key_SetCatcher(&mut g, a(1) as c_int);
            0
        }

        UI_GETCLIPBOARDDATA => {
            with_out(vm, args, 1, 2, GetClipboardData)?;
            0
        }

        UI_GETCLIENTSTATE => {
            let state = GetClientState(&g);
            vm.arg_write(args, 1, &enc_client_state(&state))?;
            0
        }

        UI_GETGLCONFIG => {
            vm.arg_write(args, 1, &enc_glconfig(&g.cls.glconfig))?;
            0
        }

        UI_GETCONFIGSTRING => {
            let cl: &ClState = &g;
            with_out(vm, args, 2, 3, |b| GetConfigString(cl, a(1) as c_int, b))? as isize
        }

        UI_LAN_LOADCACHEDSERVERS => {
            LAN_LoadCachedServers(&mut g)?;
            0
        }

        UI_LAN_SAVECACHEDSERVERS => {
            LAN_SaveServersToCache(&mut g)?;
            0
        }

        UI_LAN_ADDSERVER => LAN_AddServer(&mut g, a(1) as c_int, &vms(2)?, &vms(3)?) as isize,

        UI_LAN_REMOVESERVER => {
            LAN_RemoveServer(&mut g, a(1) as c_int, &vms(2)?);
            0
        }

        UI_LAN_GETPINGQUEUECOUNT => get_ping_queue_count(&mut g) as isize,

        UI_LAN_CLEARPING => {
            clear_ping(&mut g, a(1) as c_int);
            0
        }

        UI_LAN_GETPING => {
            let mut pingtime: c_int = 0;
            with_out(vm, args, 2, 3, |b| CL_GetPing(&mut g, a(1) as c_int, b, &mut pingtime))?;
            vm.arg_write_ints(args, 4, &[pingtime])?;
            0
        }

        UI_LAN_GETPINGINFO => {
            with_out(vm, args, 2, 3, |b| get_ping_info(&mut g, a(1) as c_int, b))?;
            0
        }

        UI_LAN_GETSERVERCOUNT => LAN_GetServerCount(&mut g, a(1) as c_int) as isize,

        UI_LAN_GETSERVERADDRESSSTRING => {
            with_out(vm, args, 3, 4, |b| LAN_GetServerAddressString(&mut g, a(1) as c_int, a(2) as c_int, b))?;
            0
        }

        UI_LAN_GETSERVERINFO => {
            // the C does nothing for a NULL buffer
            if !null(3) {
                with_out(vm, args, 3, 4, |b| LAN_GetServerInfo(&mut g, a(1) as c_int, a(2) as c_int, b))?;
            }
            0
        }

        UI_LAN_GETSERVERPING => LAN_GetServerPing(&mut g, a(1) as c_int, a(2) as c_int) as isize,

        UI_LAN_MARKSERVERVISIBLE => {
            LAN_MarkServerVisible(&mut g, a(1) as c_int, a(2) as c_int, a(3) as qboolean);
            0
        }

        UI_LAN_SERVERISVISIBLE => LAN_ServerIsVisible(&mut g, a(1) as c_int, a(2) as c_int) as isize,

        UI_LAN_UPDATEVISIBLEPINGS => CL_UpdateVisiblePings_f(&mut g, a(1) as c_int) as c_int as isize,

        UI_LAN_RESETPINGS => {
            LAN_ResetPings(&mut g, a(1) as c_int);
            0
        }

        UI_LAN_SERVERSTATUS => {
            let addr = if null(1) { None } else { Some(vms(1)?) };
            if null(2) {
                server_status(&mut g, addr.as_deref(), None)? as isize
            } else {
                with_out(vm, args, 2, 3, |b| server_status(&mut g, addr.as_deref(), Some(b)))?? as isize
            }
        }

        UI_LAN_COMPARESERVERS => LAN_CompareServers(
            &mut g,
            a(1) as c_int,
            a(2) as c_int,
            a(3) as c_int,
            a(4) as c_int,
            a(5) as c_int,
        ) as isize,

        UI_MEMORY_REMAINING => c_int::MAX as isize,

        UI_GET_CDKEY => {
            with_out(vm, args, 1, 2, |b| CLUI_GetCDKey(&mut g, b))??;
            0
        }

        UI_SET_CDKEY => {
            let key: [c_char; 16] = Rd::new(&vm.arg_read(args, 1, 16)?).chars();
            CLUI_SetCDKey(&mut g, &key)?;
            0
        }

        UI_SET_PBCLSTATUS => 0,

        UI_R_REGISTERFONT => {
            let mut font = fontInfo_t::default();
            re().RegisterFont(&vms(1)?, a(2) as c_int, &mut font);
            vm.arg_write(args, 3, &enc_font(&font))?;
            0
        }

        UI_MEMSET => {
            let mut b = vm.arg_read(args, 1, a(3) as usize)?;
            b.fill(a(2) as c_int as u8);
            vm.arg_write(args, 1, &b)?;
            0
        }

        UI_MEMCPY => {
            let src = vm.arg_read(args, 2, a(3) as usize)?;
            vm.arg_write(args, 1, &src)?;
            0
        }

        UI_STRNCPY => {
            // strncpy: the string's bytes, then NULs up to n
            let n = a(3) as usize;
            let mut b = vm.arg_read(args, 1, n)?;
            let s = vm.arg_string(args, 2, n)?;
            let s = s.to_bytes();
            let k = s.len().min(n);
            b[..k].copy_from_slice(&s[..k]);
            b[k..].fill(0);
            vm.arg_write(args, 1, &b)?;
            a(1)
        }

        UI_SIN => FloatAsInt(q3core::libm::sin(vmf(1) as f64) as f32) as isize,

        UI_COS => FloatAsInt(q3core::libm::cos(vmf(1) as f64) as f32) as isize,

        UI_ATAN2 => FloatAsInt(q3core::libm::atan2(vmf(1) as f64, vmf(2) as f64) as f32) as isize,

        UI_SQRT => FloatAsInt(vmf(1).sqrt()) as isize,

        UI_FLOOR => FloatAsInt(floor_as_gcc(vmf(1))) as isize,

        UI_CEIL => FloatAsInt(ceil_as_gcc(vmf(1))) as isize,

        UI_PC_ADD_GLOBAL_DEFINE => server().pc_add_global_define(&vms(1)?) as isize,
        UI_PC_LOAD_SOURCE => server().pc_load_source_handle(&vms(1)?) as isize,
        UI_PC_FREE_SOURCE => server().pc_free_source_handle(a(1) as c_int) as isize,
        UI_PC_READ_TOKEN => match server().pc_read_token_handle(a(1) as c_int) {
            Some(token) => {
                vm.arg_write(args, 2, &enc_pc_token(&token))?;
                1
            }
            None => 0,
        },
        UI_PC_SOURCE_FILE_AND_LINE => match server().pc_source_file_and_line(a(1) as c_int) {
            Some((name, line)) => {
                vm.arg_write(args, 2, name.to_bytes_with_nul())?;
                vm.arg_write_ints(args, 3, &[line])?;
                1
            }
            None => 0,
        },

        UI_S_STOPBACKGROUNDTRACK => {
            S_StopBackgroundTrack()?;
            0
        }
        UI_S_STARTBACKGROUNDTRACK => {
            S_StartBackgroundTrack(&vms(1)?, &vms(2)?)?;
            0
        }

        UI_REAL_TIME => {
            let (t, qtime) = Com_RealTime();
            if !null(1) {
                vm.arg_write(args, 1, &enc_qtime(&qtime))?;
            }
            t as isize
        }

        UI_CIN_PLAYCINEMATIC => {
            com_dprintf!(c!("UI_CIN_PlayCinematic\n"));
            let name = vms(1)?;
            CIN_PlayCinematic(&mut g, &name, a(2) as c_int, a(3) as c_int, a(4) as c_int, a(5) as c_int, a(6) as c_int)?
                as isize
        }

        UI_CIN_STOPCINEMATIC => CIN_StopCinematic(&mut g, a(1) as c_int)? as isize,

        UI_CIN_RUNCINEMATIC => CIN_RunCinematic(&mut g, a(1) as c_int)? as isize,

        UI_CIN_DRAWCINEMATIC => {
            CIN_DrawCinematic(&mut g, a(1) as c_int);
            0
        }

        UI_CIN_SETEXTENTS => {
            CIN_SetExtents(a(1) as c_int, a(2) as c_int, a(3) as c_int, a(4) as c_int, a(5) as c_int);
            0
        }

        UI_R_REMAP_SHADER => {
            re().RemapShader(&vms(1)?, &vms(2)?, Some(&vms(3)?));
            0
        }

        UI_VERIFY_CDKEY => {
            let key = vms(1)?;
            let chksum = if null(2) { None } else { Some(vms(2)?) };
            CL_CDKeyValidate(&key, chksum.as_deref()) as c_int as isize
        }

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
pub fn CL_ShutdownUI(g: &mut ClGuard) -> ComResult<()> {
    g.cls.keyCatchers &= !KEYCATCH_UI;
    g.cls.uiStarted = qfalse;
    let Some(vm) = uivm() else {
        return Ok(());
    };
    ui_shutdown(g)?;
    vm_free(vm);
    set_uivm(None);
    Ok(())
}

/*
====================
CL_InitUI
====================
*/
const UI_OLD_API_VERSION: c_int = 4;

pub fn CL_InitUI(g: &mut ClGuard) -> ComResult<()> {
    // load the dll or bytecode
    let interpret: vmInterpret_t = if g.cl_connectedToPureServer != 0 {
        // if sv_pure is set we only allow qvms to be loaded
        VMI_COMPILED
    } else {
        c_ftou(Cvar_VariableValue(c"vm_ui"))
    };
    let Some(vm) = g.released(|| vm_create(c"ui", CL_UISystemCalls, ModuleImports::Ui(&UI_IMPORTS), interpret))? else {
        return com_err!(ERR_FATAL as c_int, c!("VM_Create on UI failed"));
    };
    set_uivm(Some(vm));

    // sanity check
    let v = ui_get_api_version(g)?;
    if v == UI_OLD_API_VERSION {
        //		Com_Printf(S_COLOR_YELLOW "WARNING: loading old Quake III Arena User Interface version %d\n", v );
        // init for this gamestate
        let in_game_load = g.cls.state >= CA_AUTHORIZING && g.cls.state < CA_ACTIVE;
        ui_init(g, in_game_load)?;
    } else if v != UI_API_VERSION {
        return com_err!(ERR_DROP as c_int, c!("User Interface is version %d, expected %d"), v, UI_API_VERSION);
        // cls.uiStarted = qfalse; (after the Com_Error: never reached)
    } else {
        // init for this gamestate
        let in_game_load = g.cls.state >= CA_AUTHORIZING && g.cls.state < CA_ACTIVE;
        ui_init(g, in_game_load)?;
    }
    Ok(())
}

pub fn UI_usesUniqueCDKey(g: &mut ClGuard) -> ComResult<c_int> {
    if uivm().is_some() {
        Ok(ui_has_unique_cd_key(g)? as c_int)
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
pub fn UI_GameCommand(g: &mut ClGuard) -> ComResult<c_int> {
    if uivm().is_none() {
        return Ok(QFALSE);
    }

    let realtime = g.cls.realtime;
    Ok(ui_console_command(g, realtime)? as c_int)
}

// ---- the native ui's imports (q3shared's UiImports): each method is
// CL_UISystemCalls' case, with the module's references and slices where a
// QVM passes offsets into its memory. The ones that need the client's
// state enter it for the call ----

/// What VM_Create hands the native ui
pub(crate) static UI_IMPORTS: &dyn UiImports = &UiSyscalls;

struct UiSyscalls;

/// The renderer's entry points (the state is entered for the copy)
fn re() -> &'static dyn RefExport {
    enter().re.expect("renderer")
}

impl UiImports for UiSyscalls {
    fn Print(&self, string: &CStr) -> ComResult<()> {
        com_printf!(c!("%s"), string);
        Ok(())
    }

    fn Error(&self, string: &CStr) -> ComResult<()> {
        com_err!(ERR_DROP as c_int, c!("%s"), string)
    }

    fn Milliseconds(&self) -> ComResult<c_int> {
        Ok(platform().milliseconds())
    }

    fn Cvar_Register(&self, cvar: Option<&mut vmCvar_t>, var_name: &CStr, value: &CStr, flags: c_int) -> ComResult<()> {
        Cvar_Register(cvar, var_name, value, flags)
    }

    fn Cvar_Update(&self, cvar: &mut vmCvar_t) -> ComResult<()> {
        Cvar_Update(cvar)
    }

    fn Cvar_Set(&self, var_name: &CStr, value: &CStr) -> ComResult<()> {
        Cvar_Set(var_name, value)
    }

    fn Cvar_VariableValue(&self, var_name: &CStr) -> ComResult<f32> {
        Ok(Cvar_VariableValue(var_name))
    }

    fn Cvar_VariableStringBuffer(&self, var_name: &CStr, buffer: &mut [c_char]) -> ComResult<()> {
        Cvar_VariableStringBuffer(var_name, buffer);
        Ok(())
    }

    fn Cvar_SetValue(&self, var_name: &CStr, value: f32) -> ComResult<()> {
        Cvar_SetValue(var_name, value)
    }

    fn Cvar_Reset(&self, name: &CStr) -> ComResult<()> {
        Cvar_Reset(name)
    }

    fn Argc(&self) -> ComResult<c_int> {
        Ok(Cmd_Argc())
    }

    fn Argv(&self, n: c_int, buffer: &mut [c_char]) -> ComResult<()> {
        Cmd_ArgvBuffer(n, buffer);
        Ok(())
    }

    fn Cmd_ExecuteText(&self, exec_when: c_int, text: &CStr) -> ComResult<()> {
        Cbuf_ExecuteText(exec_when, text)
    }

    fn FS_FOpenFile(&self, qpath: &CStr, f: Option<&mut fileHandle_t>, mode: fsMode_t) -> ComResult<c_int> {
        let (r, h) = FS_FOpenFileByMode(qpath, mode)?;
        match f {
            Some(f) => *f = h,
            None => {
                if h != 0 {
                    FS_FCloseFile(h)?;
                }
            }
        }
        Ok(r)
    }

    fn FS_Read(&self, buffer: &mut [u8], f: fileHandle_t) -> ComResult<()> {
        FS_Read(buffer, f)?;
        Ok(())
    }

    fn FS_Write(&self, buffer: &[u8], f: fileHandle_t) -> ComResult<()> {
        FS_Write(buffer, f)?;
        Ok(())
    }

    fn FS_FCloseFile(&self, f: fileHandle_t) -> ComResult<()> {
        FS_FCloseFile(f)
    }

    fn FS_GetFileList(&self, path: &CStr, extension: &CStr, listbuf: &mut [c_char]) -> ComResult<c_int> {
        FS_GetFileList(path, extension, listbuf)
    }

    fn FS_Seek(&self, f: fileHandle_t, offset: c_long, origin: c_int) -> ComResult<c_int> {
        FS_Seek(f, offset, origin)
    }

    fn R_RegisterModel(&self, name: &CStr) -> ComResult<qhandle_t> {
        let h = re().RegisterModel(name);
        crate::statehash::note_register(crate::statehash::K_MODEL, name, h);
        Ok(h)
    }

    fn R_RegisterSkin(&self, name: &CStr) -> ComResult<qhandle_t> {
        let h = re().RegisterSkin(name);
        crate::statehash::note_register(crate::statehash::K_SKIN, name, h);
        Ok(h)
    }

    fn R_RegisterFont(&self, fontName: &CStr, pointSize: c_int, font: &mut fontInfo_t) -> ComResult<()> {
        re().RegisterFont(fontName, pointSize, font);
        Ok(())
    }

    fn R_RegisterShaderNoMip(&self, name: &CStr) -> ComResult<qhandle_t> {
        let h = re().RegisterShaderNoMip(name);
        crate::statehash::note_register(crate::statehash::K_SHADER, name, h);
        Ok(h)
    }

    fn R_ClearScene(&self) -> ComResult<()> {
        re().ClearScene();
        Ok(())
    }

    fn R_AddRefEntityToScene(&self, ent: &refEntity_t) -> ComResult<()> {
        re().AddRefEntityToScene(ent);
        Ok(())
    }

    fn R_AddPolyToScene(&self, hShader: qhandle_t, verts: &[polyVert_t]) -> ComResult<()> {
        re().AddPolyToScene(hShader, verts, 1);
        Ok(())
    }

    fn R_AddLightToScene(&self, org: &vec3_t, intensity: f32, r: f32, g: f32, b: f32) -> ComResult<()> {
        re().AddLightToScene(org, intensity, r, g, b);
        Ok(())
    }

    fn R_RenderScene(&self, fd: &refdef_t) -> ComResult<()> {
        re().RenderScene(fd);
        Ok(())
    }

    fn R_SetColor(&self, rgba: Option<&vec4_t>) -> ComResult<()> {
        re().SetColor(rgba);
        Ok(())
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
        re().DrawStretchPic(x, y, w, h, s1, t1, s2, t2, hShader);
        Ok(())
    }

    fn R_ModelBounds(&self, model: clipHandle_t, mins: &mut vec3_t, maxs: &mut vec3_t) -> ComResult<()> {
        re().ModelBounds(model, mins, maxs);
        Ok(())
    }

    fn UpdateScreen(&self) -> ComResult<()> {
        SCR_UpdateScreen(&mut enter())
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
        re().LerpTag(tag, mod_, startFrame, endFrame, frac, tagName);
        Ok(0)
    }

    fn S_StartLocalSound(&self, sfx: sfxHandle_t, channelNum: c_int) -> ComResult<()> {
        S_StartLocalSound(sfx, channelNum)
    }

    fn S_RegisterSound(&self, sample: &CStr, compressed: bool) -> ComResult<sfxHandle_t> {
        S_RegisterSound(sample, compressed as c_int)
    }

    fn Key_KeynumToStringBuf(&self, keynum: c_int, buf: &mut [c_char]) -> ComResult<()> {
        Key_KeynumToStringBuf(keynum, buf);
        Ok(())
    }

    fn Key_GetBindingBuf(&self, keynum: c_int, buf: &mut [c_char]) -> ComResult<()> {
        Key_GetBindingBuf(keynum, buf);
        Ok(())
    }

    fn Key_SetBinding(&self, keynum: c_int, binding: &CStr) -> ComResult<()> {
        Key_SetBinding(keynum, binding);
        Ok(())
    }

    fn Key_IsDown(&self, keynum: c_int) -> ComResult<bool> {
        Ok(Key_IsDown(keynum) as c_int != 0)
    }

    fn Key_GetOverstrikeMode(&self) -> ComResult<bool> {
        Ok(Key_GetOverstrikeMode() as c_int != 0)
    }

    fn Key_SetOverstrikeMode(&self, state: bool) -> ComResult<()> {
        Key_SetOverstrikeMode(state as c_int);
        Ok(())
    }

    fn Key_ClearStates(&self) -> ComResult<()> {
        Key_ClearStates(&mut enter())
    }

    fn Key_GetCatcher(&self) -> ComResult<c_int> {
        Ok(Key_GetCatcher(&enter()))
    }

    fn Key_SetCatcher(&self, catcher: c_int) -> ComResult<()> {
        Key_SetCatcher(&mut enter(), catcher);
        Ok(())
    }

    fn GetClipboardData(&self, buf: &mut [c_char]) -> ComResult<()> {
        GetClipboardData(buf);
        Ok(())
    }

    fn GetClientState(&self, state: &mut uiClientState_t) -> ComResult<()> {
        *state = GetClientState(&enter());
        Ok(())
    }

    fn GetGlconfig(&self, glconfig: &mut glconfig_t) -> ComResult<()> {
        *glconfig = enter().cls.glconfig;
        Ok(())
    }

    fn GetConfigString(&self, index: c_int, buff: &mut [c_char]) -> ComResult<c_int> {
        Ok(GetConfigString(&enter(), index, buff))
    }

    fn LAN_GetServerCount(&self, source: c_int) -> ComResult<c_int> {
        Ok(LAN_GetServerCount(&mut enter(), source))
    }

    fn LAN_GetServerAddressString(&self, source: c_int, n: c_int, buf: &mut [c_char]) -> ComResult<()> {
        LAN_GetServerAddressString(&mut enter(), source, n, buf);
        Ok(())
    }

    fn LAN_GetServerInfo(&self, source: c_int, n: c_int, buf: &mut [c_char]) -> ComResult<()> {
        LAN_GetServerInfo(&mut enter(), source, n, buf);
        Ok(())
    }

    fn LAN_GetServerPing(&self, source: c_int, n: c_int) -> ComResult<c_int> {
        Ok(LAN_GetServerPing(&mut enter(), source, n))
    }

    fn LAN_GetPingQueueCount(&self) -> ComResult<c_int> {
        Ok(get_ping_queue_count(&mut enter()) as c_int)
    }

    fn LAN_ServerStatus(&self, serverAddress: Option<&CStr>, serverStatus: Option<&mut [c_char]>) -> ComResult<c_int> {
        Ok(server_status(&mut enter(), serverAddress, serverStatus)? as c_int)
    }

    fn LAN_SaveCachedServers(&self) -> ComResult<()> {
        LAN_SaveServersToCache(&mut enter())
    }

    fn LAN_LoadCachedServers(&self) -> ComResult<()> {
        LAN_LoadCachedServers(&mut enter())
    }

    fn LAN_ResetPings(&self, n: c_int) -> ComResult<()> {
        LAN_ResetPings(&mut enter(), n);
        Ok(())
    }

    fn LAN_ClearPing(&self, n: c_int) -> ComResult<()> {
        clear_ping(&mut enter(), n);
        Ok(())
    }

    fn LAN_GetPing(&self, n: c_int, buf: &mut [c_char], pingtime: &mut c_int) -> ComResult<()> {
        CL_GetPing(&mut enter(), n, buf, pingtime);
        Ok(())
    }

    fn LAN_GetPingInfo(&self, n: c_int, buf: &mut [c_char]) -> ComResult<()> {
        get_ping_info(&mut enter(), n, buf);
        Ok(())
    }

    fn LAN_MarkServerVisible(&self, source: c_int, n: c_int, visible: bool) -> ComResult<()> {
        LAN_MarkServerVisible(&mut enter(), source, n, visible as qboolean);
        Ok(())
    }

    fn LAN_ServerIsVisible(&self, source: c_int, n: c_int) -> ComResult<c_int> {
        Ok(LAN_ServerIsVisible(&mut enter(), source, n))
    }

    fn LAN_UpdateVisiblePings(&self, source: c_int) -> ComResult<bool> {
        Ok(CL_UpdateVisiblePings_f(&mut enter(), source) as c_int != 0)
    }

    fn LAN_AddServer(&self, source: c_int, name: &CStr, addr: &CStr) -> ComResult<c_int> {
        Ok(LAN_AddServer(&mut enter(), source, name, addr))
    }

    fn LAN_RemoveServer(&self, source: c_int, addr: &CStr) -> ComResult<()> {
        LAN_RemoveServer(&mut enter(), source, addr);
        Ok(())
    }

    fn LAN_CompareServers(&self, source: c_int, sortKey: c_int, sortDir: c_int, s1: c_int, s2: c_int) -> ComResult<c_int> {
        Ok(LAN_CompareServers(&mut enter(), source, sortKey, sortDir, s1, s2))
    }

    fn MemoryRemaining(&self) -> ComResult<c_int> {
        Ok(c_int::MAX)
    }

    fn GetCDKey(&self, buf: &mut [c_char]) -> ComResult<()> {
        CLUI_GetCDKey(&mut enter(), buf)
    }

    fn SetCDKey(&self, buf: &CStr) -> ComResult<()> {
        // 16 bytes whatever the string's length: padded with NULs
        let mut key = [0 as c_char; 16];
        for (k, c) in key.iter_mut().zip(cs_chars(buf)) {
            *k = c;
        }
        CLUI_SetCDKey(&mut enter(), &key)
    }

    fn PC_AddGlobalDefine(&self, define: &CStr) -> ComResult<c_int> {
        Ok(server().pc_add_global_define(define))
    }

    fn PC_LoadSource(&self, filename: &CStr) -> ComResult<c_int> {
        Ok(server().pc_load_source_handle(filename))
    }

    fn PC_FreeSource(&self, handle: c_int) -> ComResult<c_int> {
        Ok(server().pc_free_source_handle(handle))
    }

    fn PC_ReadToken(&self, handle: c_int, pc_token: &mut pc_token_t) -> ComResult<c_int> {
        Ok(match server().pc_read_token_handle(handle) {
            Some(token) => {
                *pc_token = token;
                1
            }
            None => 0,
        })
    }

    fn PC_SourceFileAndLine(&self, handle: c_int, filename: &mut [c_char], line: &mut c_int) -> ComResult<c_int> {
        Ok(match server().pc_source_file_and_line(handle) {
            Some((name, l)) => {
                Q_strncpyz(filename, &name);
                *line = l;
                1
            }
            None => 0,
        })
    }

    fn S_StopBackgroundTrack(&self) -> ComResult<()> {
        S_StopBackgroundTrack()
    }

    fn S_StartBackgroundTrack(&self, intro: &CStr, loop_: &CStr) -> ComResult<()> {
        S_StartBackgroundTrack(intro, loop_)
    }

    fn RealTime(&self, qtime: &mut qtime_t) -> ComResult<c_int> {
        let (t, q) = Com_RealTime();
        *qtime = q;
        Ok(t as c_int)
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
        com_dprintf!(c!("UI_CIN_PlayCinematic\n"));
        CIN_PlayCinematic(&mut enter(), arg0, xpos, ypos, width, height, bits)
    }

    fn CIN_StopCinematic(&self, handle: c_int) -> ComResult<e_status> {
        CIN_StopCinematic(&mut enter(), handle)
    }

    fn CIN_RunCinematic(&self, handle: c_int) -> ComResult<e_status> {
        CIN_RunCinematic(&mut enter(), handle)
    }

    fn CIN_DrawCinematic(&self, handle: c_int) -> ComResult<()> {
        CIN_DrawCinematic(&mut enter(), handle);
        Ok(())
    }

    fn CIN_SetExtents(&self, handle: c_int, x: c_int, y: c_int, w: c_int, h: c_int) -> ComResult<()> {
        CIN_SetExtents(handle, x, y, w, h);
        Ok(())
    }

    fn R_RemapShader(&self, oldShader: &CStr, newShader: &CStr, timeOffset: &CStr) -> ComResult<()> {
        re().RemapShader(oldShader, newShader, Some(timeOffset));
        Ok(())
    }

    fn VerifyCDKey(&self, key: &CStr, chksum: Option<&CStr>) -> ComResult<bool> {
        Ok(CL_CDKeyValidate(key, chksum) as c_int != 0)
    }

    fn SetPbClStatus(&self, _status: c_int) -> ComResult<()> {
        Ok(())
    }
}

// ---- the client's calls into the ui: the native module's UiExports, or
// the QVM's vmMain. The client's state is let go for the call. ----

/// `native` for a native ui (inside vm_call_native), `qvm` (vm_call) for a
/// QVM
fn ui<R>(
    g: &mut ClGuard,
    native: impl FnOnce(&dyn UiExports) -> R,
    qvm: impl FnOnce(VmHandle) -> ComResult<R>,
) -> ComResult<R> {
    let Some(vm) = uivm() else {
        return com_err!(ERR_FATAL as c_int, c!("VM_Call with NULL vm"));
    };
    g.released(|| match ui_exports(vm) {
        Some(u) => vm_call_native(vm, || native(u)),
        None => qvm(vm),
    })
}

/// UI_GETAPIVERSION
pub(crate) fn ui_get_api_version(g: &mut ClGuard) -> ComResult<c_int> {
    ui(g, |u| u.GetApiVersion(), |vm| Ok(vm_call(vm, UI_GETAPIVERSION as c_int, &[])? as c_int))
}

/// UI_INIT
pub(crate) fn ui_init(g: &mut ClGuard, inGameLoad: bool) -> ComResult<()> {
    ui(g, |u| u.Init(inGameLoad), |vm| vm_call(vm, UI_INIT as c_int, &[inGameLoad as c_int]).map(drop))
}

/// UI_SHUTDOWN
pub(crate) fn ui_shutdown(g: &mut ClGuard) -> ComResult<()> {
    ui(g, |u| u.Shutdown(), |vm| vm_call(vm, UI_SHUTDOWN as c_int, &[]).map(drop))
}

/// UI_KEY_EVENT
pub(crate) fn ui_key_event(g: &mut ClGuard, key: c_int, down: bool) -> ComResult<()> {
    ui(g, |u| u.KeyEvent(key, down), |vm| vm_call(vm, UI_KEY_EVENT as c_int, &[key, down as c_int]).map(drop))
}

/// UI_MOUSE_EVENT
pub(crate) fn ui_mouse_event(g: &mut ClGuard, dx: c_int, dy: c_int) -> ComResult<()> {
    ui(g, |u| u.MouseEvent(dx, dy), |vm| vm_call(vm, UI_MOUSE_EVENT as c_int, &[dx, dy]).map(drop))
}

/// UI_REFRESH
pub(crate) fn ui_refresh(g: &mut ClGuard, realtime: c_int) -> ComResult<()> {
    ui(g, |u| u.Refresh(realtime), |vm| vm_call(vm, UI_REFRESH as c_int, &[realtime]).map(drop))
}

/// UI_IS_FULLSCREEN
pub(crate) fn ui_is_fullscreen(g: &mut ClGuard) -> ComResult<bool> {
    ui(g, |u| u.IsFullscreen(), |vm| Ok(vm_call(vm, UI_IS_FULLSCREEN as c_int, &[])? as c_int != 0))
}

/// UI_SET_ACTIVE_MENU
pub(crate) fn ui_set_active_menu(g: &mut ClGuard, menu: uiMenuCommand_t) -> ComResult<()> {
    ui(g, |u| u.SetActiveMenu(menu), |vm| vm_call(vm, UI_SET_ACTIVE_MENU as c_int, &[menu as c_int]).map(drop))
}

/// UI_CONSOLE_COMMAND
pub(crate) fn ui_console_command(g: &mut ClGuard, realTime: c_int) -> ComResult<bool> {
    ui(g, |u| u.ConsoleCommand(realTime), |vm| Ok(vm_call(vm, UI_CONSOLE_COMMAND as c_int, &[realTime])? as c_int != 0))
}

/// UI_DRAW_CONNECT_SCREEN
pub(crate) fn ui_draw_connect_screen(g: &mut ClGuard, overlay: bool) -> ComResult<()> {
    ui(
        g,
        |u| u.DrawConnectScreen(overlay),
        |vm| vm_call(vm, UI_DRAW_CONNECT_SCREEN as c_int, &[overlay as c_int]).map(drop),
    )
}

/// UI_HASUNIQUECDKEY
pub(crate) fn ui_has_unique_cd_key(g: &mut ClGuard) -> ComResult<bool> {
    ui(g, |u| u.HasUniqueCDKey(), |vm| Ok(vm_call(vm, UI_HASUNIQUECDKEY as c_int, &[])? == qtrue as isize))
}
