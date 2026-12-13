//! The client's C types and constants. Everything that crosses a crate
//! boundary (q_shared.h, qcommon.h, client.h, snd_local.h, the module and
//! renderer interfaces, botlib.h ...) is q3types'; what is left here is
//! what the client's own .c files define for themselves (generated once
//! by bindgen, now hand-maintained), with the layout checks that compare each
//! struct's size and field offsets with what the C compiler gave them.
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals)]
#![allow(clippy::all)]

pub use q3types::*;

/// bg_public.h's `pmtype_t` PM_INTERMISSION (cl_console.c reads
/// `cl.snap.ps.pm_type`); bg_public.h's other types are the modules'
pub const PM_INTERMISSION: ::std::ffi::c_uint = 5;

// ---- defined in cl_console.c

q3zero::zeroed_default! {
#[repr(C)]
#[derive(Clone)]
pub struct console_t {
    pub initialized: qboolean,
    pub text: [::std::ffi::c_short; 32768usize],
    pub current: ::std::ffi::c_int,
    pub x: ::std::ffi::c_int,
    pub display: ::std::ffi::c_int,
    pub linewidth: ::std::ffi::c_int,
    pub totallines: ::std::ffi::c_int,
    pub xadjust: f32,
    pub displayFrac: f32,
    pub finalFrac: f32,
    pub vislines: ::std::ffi::c_int,
    pub times: [::std::ffi::c_int; 4usize],
    pub color: vec4_t,
}
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of console_t"][::std::mem::size_of::<console_t>() - 65608usize];
    ["Alignment of console_t"][::std::mem::align_of::<console_t>() - 4usize];
    ["Offset of field: console_t::initialized"][::std::mem::offset_of!(console_t, initialized) - 0usize];
    ["Offset of field: console_t::text"][::std::mem::offset_of!(console_t, text) - 4usize];
    ["Offset of field: console_t::current"][::std::mem::offset_of!(console_t, current) - 65540usize];
    ["Offset of field: console_t::x"][::std::mem::offset_of!(console_t, x) - 65544usize];
    ["Offset of field: console_t::display"][::std::mem::offset_of!(console_t, display) - 65548usize];
    ["Offset of field: console_t::linewidth"][::std::mem::offset_of!(console_t, linewidth) - 65552usize];
    ["Offset of field: console_t::totallines"][::std::mem::offset_of!(console_t, totallines) - 65556usize];
    ["Offset of field: console_t::xadjust"][::std::mem::offset_of!(console_t, xadjust) - 65560usize];
    ["Offset of field: console_t::displayFrac"][::std::mem::offset_of!(console_t, displayFrac) - 65564usize];
    ["Offset of field: console_t::finalFrac"][::std::mem::offset_of!(console_t, finalFrac) - 65568usize];
    ["Offset of field: console_t::vislines"][::std::mem::offset_of!(console_t, vislines) - 65572usize];
    ["Offset of field: console_t::times"][::std::mem::offset_of!(console_t, times) - 65576usize];
    ["Offset of field: console_t::color"][::std::mem::offset_of!(console_t, color) - 65592usize];
};

// ---- defined in cl_scrn.c

q3zero::zeroable! {
#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct graphsamp_t {
    pub value: f32,
    pub color: ::std::ffi::c_int,
}
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of graphsamp_t"][::std::mem::size_of::<graphsamp_t>() - 8usize];
    ["Alignment of graphsamp_t"][::std::mem::align_of::<graphsamp_t>() - 4usize];
    ["Offset of field: graphsamp_t::value"][::std::mem::offset_of!(graphsamp_t, value) - 0usize];
    ["Offset of field: graphsamp_t::color"][::std::mem::offset_of!(graphsamp_t, color) - 4usize];
};

// ---- defined in cl_main.c

q3zero::zeroed_default! {
#[repr(C)]
#[derive(Clone)]
pub struct serverStatus_s {
    pub string: [::std::ffi::c_char; 8192usize],
    pub address: netadr_t,
    pub time: ::std::ffi::c_int,
    pub startTime: ::std::ffi::c_int,
    pub pending: qboolean,
    pub print: qboolean,
    pub retrieved: qboolean,
}
}
#[allow(clippy::unnecessary_operation, clippy::identity_op)]
const _: () = {
    ["Size of serverStatus_s"][::std::mem::size_of::<serverStatus_s>() - 8232usize];
    ["Alignment of serverStatus_s"][::std::mem::align_of::<serverStatus_s>() - 4usize];
    ["Offset of field: serverStatus_s::string"][::std::mem::offset_of!(serverStatus_s, string) - 0usize];
    ["Offset of field: serverStatus_s::address"][::std::mem::offset_of!(serverStatus_s, address) - 8192usize];
    ["Offset of field: serverStatus_s::time"][::std::mem::offset_of!(serverStatus_s, time) - 8212usize];
    ["Offset of field: serverStatus_s::startTime"][::std::mem::offset_of!(serverStatus_s, startTime) - 8216usize];
    ["Offset of field: serverStatus_s::pending"][::std::mem::offset_of!(serverStatus_s, pending) - 8220usize];
    ["Offset of field: serverStatus_s::print"][::std::mem::offset_of!(serverStatus_s, print) - 8224usize];
    ["Offset of field: serverStatus_s::retrieved"][::std::mem::offset_of!(serverStatus_s, retrieved) - 8228usize];
};
pub type serverStatus_t = serverStatus_s;

// ---- snd_local.h's sound types, which only the client's sound code uses.
// Their links are indices: a chunk is its index in the chunk pool
// (SndMem::buffer), a sound its index in s_knownSfx.

#[repr(C)]
#[derive(Copy, Clone)]
pub struct sndBuffer {
    pub sndChunk: [::std::ffi::c_short; 1024usize],
    /// the sound's next chunk
    pub next: q3shared::index::Idx,
    pub size: ::std::ffi::c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct sfx_t {
    /// the first chunk
    pub soundData: q3shared::index::Idx,
    pub defaultSound: qboolean,
    pub inMemory: qboolean,
    pub soundLength: ::std::ffi::c_int,
    pub soundName: [::std::ffi::c_char; 64usize],
    pub lastTimeUsed: ::std::ffi::c_int,
    /// the next sound in its sfxHash chain
    pub next: q3shared::index::Idx,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct loopSound_t {
    pub origin: vec3_t,
    pub velocity: vec3_t,
    pub sfx: q3shared::index::Idx,
    pub mergeFrame: ::std::ffi::c_int,
    pub active: qboolean,
    pub kill: qboolean,
    pub doppler: qboolean,
    pub dopplerScale: f32,
    pub oldDopplerScale: f32,
    pub framenum: ::std::ffi::c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct channel_t {
    pub allocTime: ::std::ffi::c_int,
    pub startSample: ::std::ffi::c_int,
    pub entnum: ::std::ffi::c_int,
    pub entchannel: ::std::ffi::c_int,
    pub leftvol: ::std::ffi::c_int,
    pub rightvol: ::std::ffi::c_int,
    pub master_vol: ::std::ffi::c_int,
    pub dopplerScale: f32,
    pub oldDopplerScale: f32,
    pub origin: vec3_t,
    pub fixed_origin: qboolean,
    /// the sound playing (none: the channel is free)
    pub thesfx: q3shared::index::Idx,
    pub doppler: qboolean,
}

// ---- the client's state (see lib.rs for the convention)

use q3shared::global::{Entered, Global};
use qcommon::vm::VmHandle;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicI32, Ordering};

q3zero::zeroed_default! {
/// The client's globals that every client file shares: cl_main.c's cls, cl,
/// clc, the ping and server status lists, and the other files' globals and
/// function statics that belong with them (CL_GetServerCommand's
/// bigConfigString, cl_scrn.c's debug graph and flags, cl_net_chan.c's
/// newsize). The console, keys, input, cinematics and sound have their own
/// Globals (cl_console.rs's CON ...). The cgame and ui VMs are not here: a
/// module call must not hold this state, so their handles are
/// [`cgvm`]/[`uivm`].
#[derive(Clone)]
pub struct ClState {
    pub cls: clientStatic_t,
    pub cl: clientActive_t,
    pub clc: clientConnection_t,
    /// The renderer's entry points (from GetRefAPI), while it is up
    pub re: Option<&'static dyn RefExport>,
    pub cl_pinglist: [ping_t; MAX_PINGREQUESTS as usize],
    pub cl_serverStatusList: [serverStatus_t; MAX_SERVERSTATUSREQUESTS as usize],
    pub serverStatusCount: c_int,
    /// CL_Record_f's (the C's file static, a compiler bug workaround)
    pub demoName: [c_char; MAX_QPATH as usize],
    /// CL_Shutdown's `static qboolean recursive`
    pub shutdownRecursive: qboolean,
    pub cl_connectedToPureServer: c_int,
    /// CL_GetServerCommand's `static char bigConfigString[BIG_INFO_STRING]`
    pub bigConfigString: [c_char; BIG_INFO_STRING as usize],
    pub scr_initialized: qboolean,
    /// SCR_UpdateScreen's `static int recursive`
    pub scrRecursive: c_int,
    /// the debug graph (cl_scrn.c's current and values)
    pub graphCurrent: c_int,
    pub graphValues: [graphsamp_t; 1024],
    pub newsize: c_int,
}
}

// all-zero but for clc (its netchan owns Vecs): not a const, so STATE is lazy

use std::ffi::{c_char, c_int};

q3shared::global!(static STATE: ClState = ClState::default(););

/// What Com_Printf (CL_ConsolePrint, which runs inside any client code) and
/// the renderer's callbacks (cinematics) may read of `cls` while the state
/// is held by an outer call: `cls.realtime`, `cls.keyCatchers`, `cls.state`.
/// A [`ClGuard`] refreshes it when it is entered, released or dropped, and
/// CL_Frame when it sets realtime ([`ClState::sync_mirror`]).
static MIRROR_REALTIME: q3shared::local::LocalI32 = q3shared::local_i32!(0);
static MIRROR_KEYCATCHERS: q3shared::local::LocalI32 = q3shared::local_i32!(0);
static MIRROR_STATE: q3shared::local::LocalI32 = q3shared::local_i32!(0);

/// `cls.realtime` as of the last [`ClState::sync_mirror`]
pub fn mirror_realtime() -> c_int {
    MIRROR_REALTIME.load(Ordering::Relaxed)
}
/// `cls.keyCatchers` as of the last [`ClState::sync_mirror`]
pub fn mirror_key_catchers() -> c_int {
    MIRROR_KEYCATCHERS.load(Ordering::Relaxed)
}
/// `cls.state` as of the last [`ClState::sync_mirror`]
pub fn mirror_state() -> c_int {
    MIRROR_STATE.load(Ordering::Relaxed)
}

impl ClState {
    /// Publishes realtime, keyCatchers and state for the out-of-band readers
    pub fn sync_mirror(&self) {
        MIRROR_REALTIME.store(self.cls.realtime, Ordering::Relaxed);
        MIRROR_KEYCATCHERS.store(self.cls.keyCatchers, Ordering::Relaxed);
        MIRROR_STATE.store(self.cls.state as c_int, Ordering::Relaxed);
    }
}

/// The client's state, held: what an engine entry point (a host trait
/// method, a command handler, a syscall) enters with [`enter`]. It derefs
/// to [`ClState`]. Functions that never call out to anything that can come
/// back into the client take `cl: &mut ClState`; the ones that can (a VM
/// call, Cmd_ExecuteString, Cbuf_ExecuteText(EXEC_NOW), the event loop) take
/// `g: &mut ClGuard` and call [`ClGuard::released`], which lets go of the
/// state for the call (the borrow checker then refuses any `&mut ClState`
/// still live) and takes it again after.
pub struct ClGuard(Option<Entered<'static, ClState>>);

/// The state, for as long as the guard lives. Panics if it is held already:
/// the code above released nothing before calling something that comes back.
#[track_caller]
pub fn enter() -> ClGuard {
    let g = STATE.enter();
    g.sync_mirror();
    ClGuard(Some(g))
}

impl ClGuard {
    /// Lets go of the state. Until [`ClGuard::reenter`] using the guard panics.
    pub fn release(&mut self) {
        if let Some(g) = self.0.take() {
            g.sync_mirror();
        }
    }
    /// Takes the state again after [`ClGuard::release`].
    #[track_caller]
    pub fn reenter(&mut self) {
        if self.0.is_none() {
            self.0 = Some(STATE.enter());
        }
    }
    /// Runs `f` with the state let go (a call that can re-enter the client),
    /// then takes it again. If `f` raises an error the state stays released
    /// (the error ends at Com_Frame, which re-enters when it needs it).
    #[track_caller]
    pub fn released<R>(&mut self, f: impl FnOnce() -> R) -> R {
        self.release();
        let r = f();
        self.reenter();
        r
    }
}

impl Deref for ClGuard {
    type Target = ClState;
    fn deref(&self) -> &ClState {
        self.0.as_deref().expect("client state used while released")
    }
}
impl DerefMut for ClGuard {
    fn deref_mut(&mut self) -> &mut ClState {
        self.0.as_deref_mut().expect("client state used while released")
    }
}
impl Drop for ClGuard {
    fn drop(&mut self) {
        self.release();
    }
}

/// The cgame module's VM (the C's `cgvm`), none while it is not loaded.
/// Outside [`ClState`] because the state is released across the calls into it.
q3shared::global!(static CGVM: Option<VmHandle> = None;);
/// The ui module's VM (the C's `uivm`)
q3shared::global!(static UIVM: Option<VmHandle> = None;);

pub fn cgvm() -> Option<VmHandle> {
    *CGVM.enter()
}
pub fn set_cgvm(h: Option<VmHandle>) {
    *CGVM.enter() = h;
}
pub fn uivm() -> Option<VmHandle> {
    *UIVM.enter()
}
pub fn set_uivm(h: Option<VmHandle>) {
    *UIVM.enter() = h;
}
